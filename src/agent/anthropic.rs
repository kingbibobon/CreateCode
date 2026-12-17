//! Anthropic Messages streaming adapter.

use super::shared::{
    assistant_history, available_tools, data_url_parts, image_attachments, parse_tool_args,
    resolve_tool_name, split_tool_media, tool_result_text, user_text, visible_tool_media,
    AdapterRequest, AdapterResult,
};
use crate::model::providers::{budget_for_effort, effort_values, has_budget, normalize_effort};
use crate::model::types::{ThinkingBlock, ToolCall, Usage};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn push_blocks(messages: &mut Vec<(String, Vec<Value>)>, role: &str, blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages.last_mut() {
        if last.0 == role {
            last.1.extend(blocks);
            return;
        }
    }
    messages.push((role.to_string(), blocks));
}

fn build_messages(history: &[crate::model::types::Message]) -> Vec<Value> {
    let mut messages: Vec<(String, Vec<Value>)> = Vec::new();
    let media = visible_tool_media(history);

    for message in history {
        match message {
            crate::model::types::Message::User { data } => {
                let mut blocks = Vec::new();
                for image in image_attachments(data) {
                    let Some((mime, payload)) = image.data_url.as_deref().and_then(data_url_parts)
                    else {
                        continue;
                    };
                    blocks.push(json!({
                        "type": "image",
                        "source": {"type": "base64", "media_type": mime, "data": payload}
                    }));
                }
                let text = user_text(data);
                if !text.trim().is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": "(empty message)"}));
                }
                push_blocks(&mut messages, "user", blocks);
            }
            crate::model::types::Message::Assistant { data } => {
                if !assistant_history(data) {
                    continue;
                }
                let mut blocks = Vec::new();
                for thinking in data.thinking_blocks.iter().flatten() {
                    if let Some(signature) = thinking
                        .signature
                        .as_deref()
                        .filter(|value| !value.is_empty())
                    {
                        blocks.push(json!({
                            "type": "thinking",
                            "thinking": thinking.text,
                            "signature": signature
                        }));
                    }
                }
                if !data.content.trim().is_empty() {
                    blocks.push(json!({"type": "text", "text": data.content}));
                }
                for call in &data.tool_calls {
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": call.args
                    }));
                }
                push_blocks(&mut messages, "assistant", blocks);
            }
            crate::model::types::Message::Tool { data } => {
                let (sent, note) = split_tool_media(media.get(&data.id), &["image", "document"]);
                let text = tool_result_text(data.result.as_deref(), data.status) + &note;
                let content = if sent.is_empty() {
                    json!(text)
                } else {
                    let mut parts = vec![json!({"type": "text", "text": text})];
                    for item in sent {
                        parts.push(json!({
                            "type": if item.kind == "document" { "document" } else { "image" },
                            "source": {"type": "base64", "media_type": item.mime_type, "data": item.data}
                        }));
                    }
                    Value::Array(parts)
                };
                push_blocks(
                    &mut messages,
                    "user",
                    vec![json!({
                        "type": "tool_result",
                        "tool_use_id": data.call.id,
                        "content": content,
                        "is_error": matches!(data.status, crate::model::types::ToolRunStatus::Error | crate::model::types::ToolRunStatus::Denied)
                    })],
                );
            }
        }
    }

    messages
        .into_iter()
        .map(|(role, content)| json!({"role": role, "content": content}))
        .collect()
}

#[derive(Default)]
struct Block {
    kind: String,
    text: String,
    signature: String,
    id: String,
    name: String,
    json: String,
    input: Option<Value>,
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

    let efforts = effort_values(model);
    let selected_effort = normalize_effort(&settings.effort, model);
    let thinking_requested =
        selected_effort != "none" && (!efforts.is_empty() || has_budget(model));

    let mut max_tokens = settings.max_tokens;
    let mut budget = 0u64;
    if thinking_requested && efforts.is_empty() && has_budget(model) {
        budget = budget_for_effort(&selected_effort, model);
        max_tokens = settings.max_tokens.max((budget + 1024) as u32);
        if let Some(max_output) = model.and_then(|value| value.max_output) {
            max_tokens = max_tokens.min(max_output.min(u32::MAX as u64) as u32);
        }
        budget = budget.min(max_tokens.saturating_sub(1024) as u64);
        if budget < 1024 {
            budget = 0;
        }
    }

    let wire_tools: Vec<Value> = tools
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.parameters
            })
        })
        .collect();

    let mut body = json!({
        "model": model_id,
        "max_tokens": max_tokens,
        "system": system,
        "messages": Value::Array(build_messages(history)),
        "stream": true
    });
    if !wire_tools.is_empty() {
        body["tools"] = Value::Array(wire_tools);
    }
    if thinking_requested && !efforts.is_empty() {
        let anthropic_effort = if selected_effort == "minimal" {
            "low"
        } else {
            selected_effort.as_str()
        };
        body["output_config"] = json!({"effort": anthropic_effort});
    } else if budget > 0 {
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
    } else if !thinking_requested {
        let supports_temperature = model.map(|value| value.temperature).unwrap_or(true);
        if supports_temperature {
            body["temperature"] = json!(settings.temperature);
        }
    }

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = Usage::default();
    let mut error: Option<String> = None;
    let mut blocks: BTreeMap<usize, Block> = BTreeMap::new();

    let result = crate::daemon::stream_llm(
        &settings.provider,
        "anthropic",
        model_id,
        &body,
        stop,
        &mut |data| {
            let Ok(payload) = serde_json::from_str::<Value>(data) else {
                return;
            };
            let kind = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if kind == "error" {
                error = Some(
                    payload
                        .get("error")
                        .and_then(|value| {
                            value.as_str().map(str::to_string).or_else(|| {
                                value
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                            })
                        })
                        .unwrap_or_else(|| "Anthropic returned an error.".into()),
                );
                return;
            }
            if kind == "message_start" {
                usage.input = payload
                    .get("message")
                    .and_then(|value| value.get("usage"))
                    .and_then(|value| value.get("input_tokens"))
                    .and_then(Value::as_u64);
                return;
            }
            if kind == "content_block_start" {
                let index = payload
                    .get("index")
                    .and_then(Value::as_u64)
                    .unwrap_or(blocks.len() as u64) as usize;
                let block = payload
                    .get("content_block")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let kind = block
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let text = block
                    .get("text")
                    .and_then(Value::as_str)
                    .or_else(|| block.get("thinking").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_string();
                blocks.insert(
                    index,
                    Block {
                        kind,
                        text,
                        signature: block
                            .get("signature")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        id: block
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        name: block
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        json: String::new(),
                        input: block.get("input").cloned(),
                    },
                );
                return;
            }
            if kind == "content_block_delta" {
                let index = payload.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(entry) = blocks.get_mut(&index) else {
                    return;
                };
                let Some(delta) = payload.get("delta") else {
                    return;
                };
                match delta
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                {
                    "text_delta" => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str) {
                            entry.text.push_str(text);
                            content.push_str(text);
                            on_text(text);
                        }
                    }
                    "thinking_delta" => {
                        if let Some(text) = delta.get("thinking").and_then(Value::as_str) {
                            entry.text.push_str(text);
                            reasoning.push_str(text);
                            on_reasoning(text);
                        }
                    }
                    "signature_delta" => {
                        if let Some(signature) = delta.get("signature").and_then(Value::as_str) {
                            entry.signature.push_str(signature);
                        }
                    }
                    "input_json_delta" => {
                        if let Some(json) = delta.get("partial_json").and_then(Value::as_str) {
                            entry.json.push_str(json);
                        }
                    }
                    _ => {}
                }
                return;
            }
            if kind == "message_delta" {
                if let Some(output) = payload
                    .get("usage")
                    .and_then(|value| value.get("output_tokens"))
                    .and_then(Value::as_u64)
                {
                    usage.output = Some(output);
                }
                on_usage(&usage);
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

    let available = available_tools(tools);
    let mut tool_calls = Vec::new();
    let mut thinking_blocks = Vec::new();
    for block in blocks.into_values() {
        if block.kind == "tool_use" && !block.name.is_empty() {
            let name = resolve_tool_name(&block.name, &available).ok_or_else(|| {
                format!(
                    "The model requested a tool that is not enabled: {}",
                    block.name
                )
            })?;
            let args = if !block.json.is_empty() {
                parse_tool_args(&block.json, &name)?
            } else {
                block
                    .input
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}))
            };
            tool_calls.push(ToolCall {
                id: if block.id.is_empty() {
                    format!(
                        "call_{}_{}",
                        crate::model::types::now_ms(),
                        tool_calls.len()
                    )
                } else {
                    block.id
                },
                name,
                args,
                thought_signature: None,
            });
        }
        if block.kind == "thinking" && !block.text.is_empty() {
            thinking_blocks.push(ThinkingBlock {
                text: block.text,
                signature: if block.signature.is_empty() {
                    None
                } else {
                    Some(block.signature)
                },
            });
        }
    }
    if !tool_calls.is_empty() {
        on_tool_calls(&tool_calls);
    }
    Ok(AdapterResult {
        content,
        reasoning,
        tool_calls,
        thinking_blocks,
        usage,
    })
}
