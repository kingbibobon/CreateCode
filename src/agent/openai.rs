//! OpenAI Chat Completions streaming adapter.

use super::shared::{
    assistant_history, available_tools, image_attachments, media_data_url, parse_tool_args,
    resolve_tool_name, split_tool_media, tool_result_text, user_text, visible_tool_media,
    AdapterRequest, AdapterResult,
};
use crate::model::providers::{effort_values, normalize_effort};
use crate::model::types::{ToolCall, Usage};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn build_messages(history: &[crate::model::types::Message]) -> Vec<Value> {
    let mut messages: Vec<Value> = Vec::new();
    let media = visible_tool_media(history);
    let mut pending_images: Vec<Value> = Vec::new();
    let flush = |messages: &mut Vec<Value>, pending: &mut Vec<Value>| {
        if !pending.is_empty() {
            let mut content =
                vec![json!({"type": "text", "text": "[Media returned by the tool call(s) above]"})];
            content.append(pending);
            messages.push(json!({"role": "user", "content": content}));
        }
    };

    for message in history {
        if !matches!(message, crate::model::types::Message::Tool { .. }) {
            flush(&mut messages, &mut pending_images);
        }
        match message {
            crate::model::types::Message::User { data } => {
                let images = image_attachments(data);
                if images.is_empty() {
                    let text = user_text(data);
                    if !text.trim().is_empty() {
                        messages.push(json!({"role": "user", "content": text}));
                    }
                } else {
                    let mut content = vec![json!({
                        "type": "text",
                        "text": if user_text(data).trim().is_empty() { "See the attached image.".to_string() } else { user_text(data) }
                    })];
                    for image in images {
                        content.push(json!({
                            "type": "image_url",
                            "image_url": {"url": image.data_url, "detail": "auto"}
                        }));
                    }
                    messages.push(json!({"role": "user", "content": content}));
                }
            }
            crate::model::types::Message::Assistant { data } => {
                if !assistant_history(data) {
                    continue;
                }
                let mut item = json!({
                    "role": "assistant",
                    "content": if data.content.is_empty() { Value::Null } else { json!(data.content) }
                });
                if !data.tool_calls.is_empty() {
                    item["tool_calls"] = Value::Array(
                        data.tool_calls
                            .iter()
                            .map(|call| {
                                json!({
                                    "id": call.id,
                                    "type": "function",
                                    "function": {"name": call.name, "arguments": call.args.to_string()}
                                })
                            })
                            .collect(),
                    );
                }
                messages.push(item);
            }
            crate::model::types::Message::Tool { data } => {
                let (sent, note) = split_tool_media(media.get(&data.id), &["image", "document"]);
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": data.call.id,
                    "content": tool_result_text(data.result.as_deref(), data.status) + &note
                }));
                for item in sent {
                    if item.kind == "document" {
                        pending_images.push(json!({
                            "type": "file",
                            "file": {
                                "filename": item.name.clone().unwrap_or_else(|| "document.pdf".into()),
                                "file_data": media_data_url(&item)
                            }
                        }));
                    } else {
                        pending_images.push(json!({
                            "type": "image_url",
                            "image_url": {"url": media_data_url(&item), "detail": "auto"}
                        }));
                    }
                }
            }
        }
    }
    flush(&mut messages, &mut pending_images);
    messages
}

fn uses_completion_tokens(provider: &str, model_id: &str) -> bool {
    if provider != "openai" {
        return false;
    }
    let lower = model_id.to_lowercase();
    lower.starts_with("gpt-5")
        || lower.starts_with("codex")
        || (lower.starts_with('o')
            && lower
                .chars()
                .nth(1)
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false))
}

pub fn stream(request: AdapterRequest<'_>) -> Result<AdapterResult, String> {
    let AdapterRequest {
        settings,
        model,
        history,
        system,
        tools,
        stop,
        on_text,
        on_reasoning,
        on_usage,
        on_tool_calls,
    } = request;
    let model_id = settings.model.trim();
    if model_id.is_empty() {
        return Err("Choose a model before sending a message.".into());
    }
    let available = available_tools(tools);
    let model_tools: Vec<Value> = tools
        .iter()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters
                }
            })
        })
        .collect();

    let mut body = json!({
        "model": model_id,
        "messages": {
            "placeholder": true
        },
        "stream": true
    });
    let mut messages = vec![json!({"role": "system", "content": system})];
    messages.extend(build_messages(history));
    body["messages"] = Value::Array(messages);
    if !model_tools.is_empty() {
        body["tools"] = Value::Array(model_tools);
        body["tool_choice"] = json!("auto");
    }
    if settings.provider == "openai" || settings.provider == "openrouter" {
        body["stream_options"] = json!({"include_usage": true});
    }
    if settings.provider == "openrouter" {
        body["usage"] = json!({"include": true});
    }
    if uses_completion_tokens(&settings.provider, model_id) {
        body["max_completion_tokens"] = json!(settings.max_tokens);
    } else {
        body["max_tokens"] = json!(settings.max_tokens);
    }

    let efforts = effort_values(model);
    let mut reasoning_effort = if efforts.is_empty() {
        String::new()
    } else {
        normalize_effort(&settings.effort, model)
    };
    if reasoning_effort == "none" {
        reasoning_effort.clear();
    }
    if !reasoning_effort.is_empty() {
        if settings.provider == "openrouter" {
            body["reasoning"] = json!({"effort": reasoning_effort});
        } else {
            body["reasoning_effort"] = json!(reasoning_effort);
        }
    }
    let supports_temperature = model
        .map(|value| value.temperature)
        .unwrap_or_else(|| !uses_completion_tokens(&settings.provider, model_id));
    if reasoning_effort.is_empty() && supports_temperature {
        body["temperature"] = json!(settings.temperature);
    }

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = Usage::default();
    let mut error: Option<String> = None;
    let mut calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();

    let result = crate::daemon::stream_llm(
        &settings.provider,
        "openai-chat",
        model_id,
        &body,
        stop,
        &mut |data| {
            if data == "[DONE]" {
                return;
            }
            let Ok(payload) = serde_json::from_str::<Value>(data) else {
                return;
            };
            if let Some(problem) = payload.get("error") {
                error = Some(
                    problem
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| problem.as_str())
                        .unwrap_or("The provider returned an error.")
                        .to_string(),
                );
                return;
            }
            if let Some(value) = payload.get("usage").filter(|value| value.is_object()) {
                usage.input = value.get("prompt_tokens").and_then(Value::as_u64);
                usage.output = value.get("completion_tokens").and_then(Value::as_u64);
                usage.cost = value
                    .get("cost")
                    .and_then(Value::as_f64)
                    .filter(|cost| cost.is_finite());
                on_usage(&usage);
            }
            let Some(delta) = payload
                .get("choices")
                .and_then(Value::as_array)
                .and_then(|choices| choices.first())
                .and_then(|choice| choice.get("delta"))
            else {
                return;
            };
            if let Some(text) = delta.get("content").and_then(Value::as_str) {
                if !text.is_empty() {
                    content.push_str(text);
                    on_text(text);
                }
            }
            let reasoning_delta = delta
                .get("reasoning_content")
                .and_then(Value::as_str)
                .or_else(|| delta.get("reasoning").and_then(Value::as_str))
                .map(str::to_string)
                .or_else(|| {
                    delta
                        .get("reasoning_details")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|item| item.get("text").and_then(Value::as_str))
                                .collect::<String>()
                        })
                })
                .unwrap_or_default();
            if !reasoning_delta.is_empty() {
                reasoning.push_str(&reasoning_delta);
                on_reasoning(&reasoning_delta);
            }
            if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for (fallback, call) in tool_calls.iter().enumerate() {
                    let index = call
                        .get("index")
                        .and_then(Value::as_u64)
                        .map(|value| value as usize)
                        .unwrap_or(fallback);
                    let entry = calls.entry(index).or_default();
                    if let Some(id) = call.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry.0 = id.to_string();
                        }
                    }
                    if let Some(function) = call.get("function") {
                        if let Some(name) = function.get("name").and_then(Value::as_str) {
                            if !name.is_empty() {
                                entry.1 = name.to_string();
                            }
                        }
                        if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                            entry.2.push_str(arguments);
                        }
                    }
                }
            }
        },
    );

    if let Err(problem) = result {
        if stop.stopped() || problem.is_aborted() {
            return Err("Stopped.".into());
        }
        return Err(problem.message);
    }
    if let Some(problem) = error {
        return Err(problem);
    }
    let mut tool_calls = Vec::new();
    for (index, (id, name, arguments)) in calls {
        if name.is_empty() {
            continue;
        }
        let name = resolve_tool_name(&name, &available)
            .ok_or_else(|| format!("The model requested a tool that is not enabled: {name}"))?;
        let args = parse_tool_args(&arguments, &name)?;
        tool_calls.push(ToolCall {
            id: if id.is_empty() {
                format!("call_{}_{}", crate::model::types::now_ms(), index)
            } else {
                id
            },
            name,
            args,
            thought_signature: None,
        });
    }
    if !tool_calls.is_empty() {
        on_tool_calls(&tool_calls);
    }
    Ok(AdapterResult {
        content,
        reasoning,
        tool_calls,
        thinking_blocks: Vec::new(),
        usage,
    })
}
