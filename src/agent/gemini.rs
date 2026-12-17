//! Google Gemini streaming adapter (`generateContent` SSE).

use super::shared::{
    assistant_history, available_tools, data_url_parts, image_attachments, resolve_tool_name,
    split_tool_media, tool_result_text, user_text, visible_tool_media, AdapterRequest,
    AdapterResult,
};
use crate::model::providers::{
    budget_for_effort, effort_values, has_budget, has_toggle, normalize_effort,
};
use crate::model::types::{ToolCall, Usage};
use serde_json::{json, Map, Value};

fn push_contents(contents: &mut Vec<(String, Vec<Value>)>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = contents.last_mut() {
        if last.0 == role {
            last.1.extend(parts);
            return;
        }
    }
    contents.push((role.to_string(), parts));
}

fn build_contents(history: &[crate::model::types::Message]) -> Vec<Value> {
    let mut contents: Vec<(String, Vec<Value>)> = Vec::new();
    let media = visible_tool_media(history);
    let mut pending_images: Vec<Value> = Vec::new();
    let flush = |contents: &mut Vec<(String, Vec<Value>)>, pending: &mut Vec<Value>| {
        if !pending.is_empty() {
            let mut parts = vec![json!({"text": "[Media returned by the tool call(s) above]"})];
            parts.append(pending);
            push_contents(contents, "user", parts);
        }
    };

    for message in history {
        if !matches!(message, crate::model::types::Message::Tool { .. }) {
            flush(&mut contents, &mut pending_images);
        }
        match message {
            crate::model::types::Message::User { data } => {
                let mut parts = Vec::new();
                for image in image_attachments(data) {
                    let Some((mime, payload)) = image.data_url.as_deref().and_then(data_url_parts)
                    else {
                        continue;
                    };
                    parts.push(json!({"inlineData": {"mimeType": mime, "data": payload}}));
                }
                let text = user_text(data);
                if !text.trim().is_empty() {
                    parts.push(json!({"text": text}));
                }
                if parts.is_empty() {
                    parts.push(json!({"text": "(empty message)"}));
                }
                push_contents(&mut contents, "user", parts);
            }
            crate::model::types::Message::Assistant { data } => {
                if !assistant_history(data) {
                    continue;
                }
                let mut parts = Vec::new();
                if !data.content.trim().is_empty() {
                    parts.push(json!({"text": data.content}));
                }
                for call in &data.tool_calls {
                    let mut part = json!({
                        "functionCall": {"name": call.name, "args": call.args}
                    });
                    if let Some(signature) = call
                        .thought_signature
                        .as_deref()
                        .filter(|value| !value.is_empty())
                    {
                        part["thoughtSignature"] = json!(signature);
                    }
                    parts.push(part);
                }
                push_contents(&mut contents, "model", parts);
            }
            crate::model::types::Message::Tool { data } => {
                let (sent, note) =
                    split_tool_media(media.get(&data.id), &["image", "audio", "document"]);
                let mut response = json!({
                    "result": tool_result_text(data.result.as_deref(), data.status) + &note
                });
                if matches!(
                    data.status,
                    crate::model::types::ToolRunStatus::Error
                        | crate::model::types::ToolRunStatus::Denied
                ) {
                    response["isError"] = json!(true);
                }
                push_contents(
                    &mut contents,
                    "user",
                    vec![json!({
                        "functionResponse": {"name": data.call.name, "response": response}
                    })],
                );
                for item in sent {
                    pending_images.push(json!({
                        "inlineData": {"mimeType": item.mime_type, "data": item.data}
                    }));
                }
            }
        }
    }
    flush(&mut contents, &mut pending_images);
    contents
        .into_iter()
        .map(|(role, parts)| json!({"role": role, "parts": parts}))
        .collect()
}

fn clean_schema(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(clean_schema).collect()),
        Value::Object(map) => {
            let mut result = Map::new();
            for (key, entry) in map {
                if key == "additionalProperties" || key == "$schema" {
                    continue;
                }
                result.insert(key.clone(), clean_schema(entry));
            }
            Value::Object(result)
        }
        other => other.clone(),
    }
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
    let budget = if has_budget(model) {
        budget_for_effort(&selected_effort, model)
    } else {
        0
    };
    let thinking_requested = selected_effort != "none" && (!efforts.is_empty() || budget > 0);
    let mut max_output = settings.max_tokens;
    if thinking_requested && budget > 0 {
        max_output = max_output.max((budget + 2048) as u32);
        if let Some(limit) = model.and_then(|value| value.max_output) {
            max_output = max_output.min(limit.min(u32::MAX as u64) as u32);
        }
    }

    let mut generation = json!({"maxOutputTokens": max_output});
    if model.map(|value| value.temperature).unwrap_or(true) {
        generation["temperature"] = json!(settings.temperature);
    }
    if thinking_requested && !efforts.is_empty() {
        generation["thinkingConfig"] = json!({
            "thinkingLevel": selected_effort.to_uppercase(),
            "includeThoughts": true
        });
    } else if thinking_requested && budget > 0 {
        generation["thinkingConfig"] = json!({
            "thinkingBudget": budget.min((max_output.saturating_sub(1024)).max(1024) as u64),
            "includeThoughts": true
        });
    } else if thinking_requested && has_toggle(model) {
        generation["thinkingConfig"] = json!({"includeThoughts": true});
    }

    let mut body = json!({
        "systemInstruction": {"parts": [{"text": system}]},
        "contents": Value::Array(build_contents(history)),
        "generationConfig": generation
    });
    if !tools.is_empty() {
        body["tools"] = json!([{
            "functionDeclarations": tools
                .iter()
                .map(|tool| json!({
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": clean_schema(&tool.parameters)
                }))
                .collect::<Vec<_>>()
        }]);
        body["toolConfig"] = json!({"functionCallingConfig": {"mode": "AUTO"}});
    }

    let available = available_tools(tools);
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = Usage::default();
    let mut error: Option<String> = None;
    let mut calls: Vec<(String, Value, Option<String>)> = Vec::new();
    let mut pending_signature: Option<String> = None;
    let mut finish_reason = String::new();

    let result = crate::daemon::stream_llm(
        &settings.provider,
        "gemini",
        model_id,
        &body,
        stop,
        &mut |data| {
            let Ok(payload) = serde_json::from_str::<Value>(data) else {
                return;
            };
            if let Some(message) = payload
                .get("error")
                .and_then(|value| value.get("message"))
                .and_then(Value::as_str)
            {
                error = Some(message.to_string());
                return;
            }
            if let Some(reason) = payload
                .get("promptFeedback")
                .and_then(|value| value.get("blockReason"))
                .and_then(Value::as_str)
            {
                error = Some(format!("Gemini blocked this request ({reason})."));
                return;
            }
            if let Some(meta) = payload.get("usageMetadata") {
                usage.input = meta.get("promptTokenCount").and_then(Value::as_u64);
                let candidates = meta.get("candidatesTokenCount").and_then(Value::as_u64);
                let thoughts = meta
                    .get("thoughtsTokenCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                usage.output = match (candidates, thoughts) {
                    (Some(value), 0) => Some(value),
                    (Some(value), thoughts) => Some(value + thoughts),
                    (None, 0) => None,
                    (None, thoughts) => Some(thoughts),
                };
                on_usage(&usage);
            }
            let Some(candidate) = payload
                .get("candidates")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
            else {
                return;
            };
            if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                finish_reason = reason.to_string();
            }
            let Some(parts) = candidate
                .get("content")
                .and_then(|value| value.get("parts"))
                .and_then(Value::as_array)
            else {
                return;
            };
            for part in parts {
                let signature = part
                    .get("thoughtSignature")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(value) = signature.clone() {
                    pending_signature = Some(value);
                }
                if let Some(text) = part
                    .get("text")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                {
                    if part.get("thought").and_then(Value::as_bool) == Some(true) {
                        reasoning.push_str(text);
                        on_reasoning(text);
                    } else {
                        content.push_str(text);
                        on_text(text);
                    }
                }
                if let Some(call) = part.get("functionCall") {
                    if let Some(name) = call.get("name").and_then(Value::as_str) {
                        let Some(resolved) = resolve_tool_name(name, &available) else {
                            error = Some(format!(
                                "Gemini requested a tool that is not enabled: {name}"
                            ));
                            return;
                        };
                        calls.push((
                            resolved,
                            call.get("args").cloned().unwrap_or_else(|| json!({})),
                            signature.or_else(|| pending_signature.take()),
                        ));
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
    if finish_reason == "SAFETY" || finish_reason == "RECITATION" {
        return Err(format!(
            "Gemini stopped the response ({}).",
            finish_reason.to_lowercase()
        ));
    }

    let mut tool_calls = Vec::new();
    for (index, (name, args, signature)) in calls.into_iter().enumerate() {
        tool_calls.push(ToolCall {
            id: format!("gemini_{}_{}", crate::model::types::now_ms(), index),
            name,
            args,
            thought_signature: signature,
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
