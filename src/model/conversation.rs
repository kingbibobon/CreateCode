//! Presentation model for a flat message log: one turn per user message,
//! tool rounds folded into a single `tools` segment.  Mirrors
//! `src/lib/conversation.ts`; nothing here is stored on disk.

use crate::model::types::{AssistantMessage, Message, ToolMessage, UserMessage};

#[derive(Debug, Clone)]
pub enum TurnSegment {
    Assistant(AssistantMessage),
    Tools(Vec<ToolMessage>),
}

#[derive(Debug, Clone)]
pub struct ConversationTurn {
    pub id: String,
    pub user: Option<UserMessage>,
    pub segments: Vec<TurnSegment>,
}

impl ConversationTurn {
    pub fn tools(&self) -> Vec<&ToolMessage> {
        let mut out = Vec::new();
        for segment in &self.segments {
            if let TurnSegment::Tools(tools) = segment {
                out.extend(tools.iter());
            }
        }
        out
    }

    pub fn assistants(&self) -> Vec<&AssistantMessage> {
        let mut out = Vec::new();
        for segment in &self.segments {
            if let TurnSegment::Assistant(message) = segment {
                out.push(message);
            }
        }
        out
    }
}

fn has_body(message: &AssistantMessage) -> bool {
    !message.content.trim().is_empty()
        || !message.reasoning.trim().is_empty()
        || message.error.is_some()
        || message.stopped
}

pub fn group_conversation_turns(messages: &[Message]) -> Vec<ConversationTurn> {
    let mut turns: Vec<ConversationTurn> = Vec::new();
    let mut pending: Vec<ToolMessage> = Vec::new();
    let mut current: Option<usize> = None;

    for message in messages {
        match message {
            Message::Tool { data } => {
                if current.is_some() {
                    pending.push(data.clone());
                }
                continue;
            }
            Message::User { data } => {
                if let Some(index) = current {
                    flush_tools(&mut turns, index, &mut pending);
                }
                turns.push(ConversationTurn {
                    id: data.id.clone(),
                    user: Some(data.clone()),
                    segments: Vec::new(),
                });
                current = Some(turns.len() - 1);
                continue;
            }
            Message::Assistant { data } => {
                if !has_body(data) && !data.tool_calls.is_empty() {
                    continue;
                }
                let index = match current {
                    Some(index) => index,
                    None => {
                        turns.push(ConversationTurn {
                            id: data.id.clone(),
                            user: None,
                            segments: Vec::new(),
                        });
                        current = Some(turns.len() - 1);
                        turns.len() - 1
                    }
                };
                flush_tools(&mut turns, index, &mut pending);
                turns[index]
                    .segments
                    .push(TurnSegment::Assistant(data.clone()));
            }
        }
    }
    if let Some(index) = current {
        flush_tools(&mut turns, index, &mut pending);
    }
    turns
}

fn flush_tools(turns: &mut [ConversationTurn], index: usize, pending: &mut Vec<ToolMessage>) {
    if pending.is_empty() {
        return;
    }
    turns[index]
        .segments
        .push(TurnSegment::Tools(std::mem::take(pending)));
}

pub fn last_assistant_id(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .rev()
        .find_map(|message| message.assistant_ref().map(|data| data.id.clone()))
}

pub fn total_turn_usage(turn: &ConversationTurn) -> (u64, u64) {
    let mut input = 0;
    let mut output = 0;
    for message in turn.assistants() {
        if let Some(usage) = &message.usage {
            input += usage.input.unwrap_or(0);
            output += usage.output.unwrap_or(0);
        }
    }
    (input, output)
}

pub fn assistant_meta_line(message: &AssistantMessage, show_estimate: bool) -> String {
    let mut bits: Vec<String> = Vec::new();
    if let Some(usage) = &message.usage {
        if let Some(input) = usage.input.filter(|value| *value > 0) {
            bits.push(format!("{} in", format_tokens(input)));
        }
        if let Some(output) = usage.output.filter(|value| *value > 0) {
            bits.push(format!("{} out", format_tokens(output)));
        }
    }
    if bits.is_empty() && show_estimate && !message.content.trim().is_empty() {
        let estimate = (message.content.chars().count() as u64 + 3) / 4;
        bits.push(format!("~{} out", format_tokens(estimate)));
    }
    if let Some(duration) = message.duration_ms {
        bits.push(format!("{:.1}s", duration as f64 / 1000.0));
    }
    bits.join(" · ")
}

pub fn format_tokens(value: u64) -> String {
    if value >= 1_000_000 {
        let millions = value as f64 / 1_000_000.0;
        if value >= 10_000_000 {
            format!("{millions:.0}M")
        } else {
            format!("{millions:.1}M")
        }
    } else if value >= 1_000 {
        let thousands = value as f64 / 1_000.0;
        if value >= 10_000 {
            format!("{thousands:.0}k")
        } else {
            format!("{thousands:.1}k")
        }
    } else {
        value.to_string()
    }
}

/// The token estimate used by the composer's context meter.  Conservative on
/// purpose (3 chars/token) so compaction happens before the model runs out.
pub const CHARS_PER_TOKEN: u64 = 3;
pub const AUTO_COMPACT_THRESHOLD: f64 = 0.85;
const SYSTEM_OVERHEAD: u64 = 2_000;

pub fn estimate_message_tokens(message: &Message) -> u64 {
    match message {
        Message::User { data } => {
            let attachments: usize = data
                .attachments
                .as_ref()
                .map(|items| {
                    items
                        .iter()
                        .map(|a| a.text.as_deref().map(str::len).unwrap_or(0))
                        .sum()
                })
                .unwrap_or(0);
            ((data.content.chars().count() + attachments) as u64 / CHARS_PER_TOKEN) + 4
        }
        Message::Assistant { data } => {
            let tool_chars: usize = data
                .tool_calls
                .iter()
                .map(|call| call.args.to_string().len() + call.name.len() + 10)
                .sum();
            ((data.content.chars().count() + data.reasoning.chars().count() + tool_chars) as u64
                / CHARS_PER_TOKEN)
                + 4
        }
        Message::Tool { data } => {
            (data.result.as_deref().map(str::len).unwrap_or(0) as u64 / CHARS_PER_TOKEN) + 4
        }
    }
}

pub fn estimate_session_tokens(messages: &[Message]) -> u64 {
    messages.iter().map(estimate_message_tokens).sum()
}

pub fn context_limit(model: Option<&crate::model::types::ModelInfo>) -> u64 {
    model.and_then(|m| m.context).unwrap_or(128_000)
}

pub fn get_context_usage(
    messages: &[Message],
    model: Option<&crate::model::types::ModelInfo>,
) -> (u64, u64, u32) {
    let used = estimate_session_tokens(messages) + SYSTEM_OVERHEAD;
    let limit = context_limit(model).max(1);
    let ratio = (used as f64 / limit as f64).min(1.0);
    (used, limit, (ratio * 100.0).round() as u32)
}

pub fn should_auto_compact(
    messages: &[Message],
    model: Option<&crate::model::types::ModelInfo>,
) -> bool {
    let used = estimate_session_tokens(messages) + SYSTEM_OVERHEAD;
    used as f64 / context_limit(model).max(1) as f64 >= AUTO_COMPACT_THRESHOLD
}
