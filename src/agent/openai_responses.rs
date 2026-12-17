//! OpenAI Responses API streaming adapter.

use super::shared::{
    assistant_history, available_tools, image_attachments, media_data_url, parse_tool_args,
    resolve_tool_name, split_tool_media, tool_result_text, user_text, visible_tool_media,
    AdapterRequest, AdapterResult,
};
use crate::model::providers::{effort_values, normalize_effort};
use crate::model::types::{ToolCall, Usage};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn build_input(history: &[crate::model::types::Message]) -> Vec<Value> {
    let mut input = Vec::new();
    let media = visible_tool_media(history);
    for message in history {
        match message {
            crate::model::types::Message::User { data } => {
                let images = image_attachments(data);
                let text = {
                    let value = user_text(data);
                    if value.trim().is_empty() && !images.is_empty() {
                        "See the attached image.".to_string()
                    } else {
                        value
                    }
                };
                if text.trim().is_empty() && images.is_empty() {
                    continue;
                }
                if images.is_empty() {
                    input.push(json!({"role": "user", "content": text}));
                } else {
                    let mut content = vec![json!({"type": "input_text", "text": text})];
                    for image in images {
                        content.push(json!({
                            "type": "input_image",
                            "image_url": image.data_url,
                            "detail": "auto"
                        }));
                    }
                    input.push(json!({"role": "user", "content": content}));
                }
            }
            crate::model::types::Message::Assistant { data } => {
                if !assistant_history(data) {
                    continue;
                }
                if !data.content.trim().is_empty() {
                    input.push(json!({"role": "assistant", "content": data.content}));
                }
                for call in &data.tool_calls {
                    input.push(json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": call.name,
                        "arguments": call.args.to_string()
                    }));
                }
            }
            crate::model::types::Message::Tool { data } => {
                let (sent, note) = split_tool_media(media.get(&data.id), &["image", "document"]);
                let text = tool_result_text(data.result.as_deref(), data.status) + &note;
                let output = if sent.is_empty() {
                    json!(text)
                } else {
                    let mut parts = vec![json!({"type": "input_text", "text": text})];
                    for item in sent {
                        if item.kind == "document" {
                            parts.push(json!({
                                "type": "input_file",
                                "filename": item.name.clone().unwrap_or_else(|| "document.pdf".into()),
                                "file_data": media_data_url(&item)
                            }));
                        } else {
                            parts.push(json!({
                                "type": "input_image",
                                "image_url": media_data_url(&item),
                                "detail": "auto"
                            }));
                        }
                    }
                    Value::Array(parts)
                };
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": data.call.id,
                    "output": output
                }));
            }
        }
    }
    input
}

fn record(value: Option<&Value>) -> Value {
    value.cloned().unwrap_or_else(|| json!({}))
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
    let mut body = json!({
        "model": model_id,
        "instructions": system,
        "input": Value::Array(build_input(history)),
        "max_output_tokens": settings.max_tokens,
        "tool_choice": "auto"
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(
            tools
                .iter()
                .map(|tool| {
                    json!({
                        "type": "function",
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                        "strict": false
                    })
                })
                .collect(),
        );
    }
    let efforts = effort_values(model);
    let effort = if efforts.is_empty() {
        "none".to_string()
    } else {
        normalize_effort(&settings.effort, model)
    };
    if effort != "none" {
        body["reasoning"] = json!({"effort": effort});
    }

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = Usage::default();
    let mut error: Option<String> = None;
    let mut calls: BTreeMap<String, (usize, String, String, String)> = BTreeMap::new();
    let mut order = 0usize;

    let result = crate::daemon::stream_llm(
        &settings.provider,
        "openai-responses",
        model_id,
        &body,
        stop,
        &mut |data| {
            if data == "[DONE]" {
                return;
            }
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                return;
            };
            let kind = event
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if kind == "error" || kind == "response.failed" {
                let detail = record(event.get("response"))
                    .get("error")
                    .cloned()
                    .or_else(|| event.get("error").cloned())
                    .or_else(|| event.get("message").cloned());
                let message = detail
                    .as_ref()
                    .and_then(|value| {
                        value.as_str().map(str::to_string).or_else(|| {
                            value
                                .get("message")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                        })
                    })
                    .unwrap_or_else(|| "The model request failed.".into());
                error = Some(message);
                return;
            }
            if kind == "response.output_text.delta" {
                if let Some(delta) = event.get("delta").and_then(Value::as_str) {
                    content.push_str(delta);
                    on_text(delta);
                }
                return;
            }
            if kind == "response.reasoning_summary_text.delta"
                || kind == "response.reasoning_text.delta"
            {
                if let Some(delta) = event.get("delta").and_then(Value::as_str) {
                    reasoning.push_str(delta);
                    on_reasoning(delta);
                }
                return;
            }
            if kind == "response.output_item.added" || kind == "response.output_item.done" {
                let item = record(event.get("item"));
                if item.get("type").and_then(Value::as_str) == Some("function_call") {
                    let key = item
                        .get("id")
                        .and_then(Value::as_str)
                        .or_else(|| item.get("call_id").and_then(Value::as_str));
                    if let Some(key) = key {
                        let entry = calls.entry(key.to_string()).or_insert_with(|| {
                            let current = order;
                            order += 1;
                            (current, String::new(), String::new(), String::new())
                        });
                        if let Some(id) = item.get("call_id").and_then(Value::as_str) {
                            entry.1 = id.to_string();
                        }
                        if let Some(name) = item.get("name").and_then(Value::as_str) {
                            entry.2 = name.to_string();
                        }
                        if let Some(args) = item.get("arguments").and_then(Value::as_str) {
                            entry.3 = args.to_string();
                        }
                    }
                }
                return;
            }
            if kind == "response.function_call_arguments.delta" {
                let key = event
                    .get("item_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(entry) = calls.get_mut(key) {
                    if let Some(delta) = event.get("delta").and_then(Value::as_str) {
                        entry.3.push_str(delta);
                    }
                }
                return;
            }
            if kind == "response.function_call_arguments.done" {
                let key = event
                    .get("item_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(entry) = calls.get_mut(key) {
                    if let Some(args) = event.get("arguments").and_then(Value::as_str) {
                        entry.3 = args.to_string();
                    }
                }
                return;
            }
            if kind == "response.completed" {
                let done = record(event.get("response"));
                let value = record(done.get("usage"));
                if value.get("input_tokens").is_some() || value.get("output_tokens").is_some() {
                    usage.input = value.get("input_tokens").and_then(Value::as_u64);
                    usage.output = value.get("output_tokens").and_then(Value::as_u64);
                    on_usage(&usage);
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
    let mut ordered: Vec<(usize, String, String, String)> = calls.into_values().collect();
    ordered.sort_by_key(|entry| entry.0);
    let mut tool_calls = Vec::new();
    for (_, id, name, args) in ordered {
        if name.is_empty() {
            continue;
        }
        let name = resolve_tool_name(&name, &available)
            .ok_or_else(|| format!("The model requested a tool that is not enabled: {name}"))?;
        tool_calls.push(ToolCall {
            id: if id.is_empty() {
                format!(
                    "call_{}_{}",
                    crate::model::types::now_ms(),
                    tool_calls.len()
                )
            } else {
                id
            },
            args: parse_tool_args(&args, &name)?,
            name,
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
