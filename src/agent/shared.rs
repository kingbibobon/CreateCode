//! Shared adapter plumbing: the request shape, message conversion helpers and
//! tool-schema utilities.  Mirrors `src/agent/adapters/shared.ts`.

use crate::model::types::{
    AppSettings, Attachment, AttachmentKind, Message, ModelInfo, ToolCall, ToolMedia, Usage,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

impl ToolSchema {
    pub fn new(name: &str, description: &str, parameters: Value) -> Self {
        Self {
            name: name.to_string(),
            description: description.to_string(),
            parameters,
        }
    }
}

pub struct AdapterRequest<'a> {
    pub settings: &'a AppSettings,
    pub model: Option<&'a ModelInfo>,
    pub history: &'a [Message],
    pub system: &'a str,
    pub tools: &'a [ToolSchema],
    pub stop: &'a dyn crate::daemon::StopSignal,
    pub on_text: &'a mut dyn FnMut(&str),
    pub on_reasoning: &'a mut dyn FnMut(&str),
    pub on_usage: &'a mut dyn FnMut(&Usage),
    pub on_tool_calls: &'a mut dyn FnMut(&[ToolCall]),
}

#[derive(Debug, Clone, Default)]
pub struct AdapterResult {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub thinking_blocks: Vec<crate::model::types::ThinkingBlock>,
    pub usage: Usage,
}

pub fn user_text(message: &crate::model::types::UserMessage) -> String {
    let mut parts: Vec<String> = vec![message.content.clone()];
    for attachment in message.attachments.iter().flatten() {
        if attachment.kind == AttachmentKind::Text {
            if let Some(text) = attachment.text.as_deref().filter(|value| !value.is_empty()) {
                parts.push(format!(
                    "\n\n--- Attached file: {} ---\n{}",
                    attachment.name, text
                ));
            }
        }
    }
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

pub fn assistant_history(message: &crate::model::types::AssistantMessage) -> bool {
    !message.content.trim().is_empty() || !message.tool_calls.is_empty()
}

pub fn image_attachments(message: &crate::model::types::UserMessage) -> Vec<&Attachment> {
    message
        .attachments
        .iter()
        .flatten()
        .filter(|attachment| {
            attachment.kind == AttachmentKind::Image && attachment.data_url.is_some()
        })
        .collect()
}

pub fn parse_tool_args(raw: &str, tool_name: &str) -> Result<Value, String> {
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(value) if value.is_object() => Ok(value),
        Ok(_) => Err(format!(
            "The model returned invalid arguments for {tool_name}: arguments must be a JSON object"
        )),
        Err(error) => Err(format!(
            "The model returned invalid arguments for {tool_name}: {error}"
        )),
    }
}

pub fn tool_result_text(
    result: Option<&str>,
    status: crate::model::types::ToolRunStatus,
) -> String {
    use crate::model::types::ToolRunStatus;
    match (status, result) {
        (ToolRunStatus::Done, Some(value)) => value.to_string(),
        (ToolRunStatus::Done, None) => "(no output)".into(),
        (ToolRunStatus::Denied, _) => "The user denied this tool call.".into(),
        (ToolRunStatus::Error, Some(value)) => format!("Tool error: {value}"),
        (ToolRunStatus::Error, None) => "Tool error: unknown error".into(),
        (ToolRunStatus::Awaiting, _) => "The tool call was interrupted before approval.".into(),
        (_, Some(value)) => value.to_string(),
        (_, None) => "(no output)".into(),
    }
}

/// Only the newest four tool messages keep their media; older ones fall back to text.
const MEDIA_TOOL_RESULTS_KEPT: usize = 4;

pub fn visible_tool_media(history: &[Message]) -> HashMap<String, Vec<ToolMedia>> {
    let mut out = HashMap::new();
    for message in history.iter().rev() {
        if out.len() >= MEDIA_TOOL_RESULTS_KEPT {
            break;
        }
        if let Message::Tool { data } = message {
            if data.status == crate::model::types::ToolRunStatus::Done {
                if let Some(media) = data.media.as_ref().filter(|items| !items.is_empty()) {
                    out.insert(data.id.clone(), media.clone());
                }
            }
        }
    }
    out
}

pub fn split_tool_media(
    media: Option<&Vec<ToolMedia>>,
    supported: &[&str],
) -> (Vec<ToolMedia>, String) {
    let mut sent = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for item in media.into_iter().flatten() {
        if supported.contains(&item.kind.as_str()) {
            sent.push(item.clone());
        } else {
            skipped.push(format!(
                "{} {}{}",
                item.kind,
                item.mime_type,
                item.name
                    .as_deref()
                    .map(|name| format!(" ({name})"))
                    .unwrap_or_default()
            ));
        }
    }
    let note = if skipped.is_empty() {
        String::new()
    } else {
        format!(
            "\n[Not shown to you: {} — this provider cannot read that content type.]",
            skipped.join(", ")
        )
    };
    (sent, note)
}

pub fn media_data_url(item: &ToolMedia) -> String {
    format!("data:{};base64,{}", item.mime_type, item.data)
}

pub fn data_url_parts(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let (mime, data) = rest.split_once(";base64,")?;
    Some((mime, data))
}

const TOOL_ALIASES: &[(&str, &str)] = &[
    ("read", "read_file"),
    ("readfile", "read_file"),
    ("read-file", "read_file"),
    ("view", "read_file"),
    ("cat", "read_file"),
    ("list", "list_files"),
    ("ls", "list_files"),
    ("listfiles", "list_files"),
    ("list-files", "list_files"),
    ("search", "grep"),
    ("write", "write_file"),
    ("writefile", "write_file"),
    ("edit", "edit_file"),
];

pub fn resolve_tool_name(name: &str, available: &HashSet<String>) -> Option<String> {
    if available.contains(name) {
        return Some(name.to_string());
    }
    let key: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    TOOL_ALIASES
        .iter()
        .find(|(alias, _)| *alias == key)
        .map(|(_, target)| *target)
        .filter(|target| available.contains(*target))
        .map(str::to_string)
}

pub fn available_tools(tools: &[ToolSchema]) -> HashSet<String> {
    tools.iter().map(|tool| tool.name.clone()).collect()
}

/// Truncate a string at a char boundary.
pub fn clip(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max).collect();
    out.push('…');
    out
}

pub fn builtin_tools() -> Vec<ToolSchema> {
    let obj = |properties: Value, required: Vec<&str>| {
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    };
    vec![
        ToolSchema::new(
            "shell",
            "Run a command in the user's default shell from the workspace root. The working directory resets between calls. Prefer dedicated file and git tools for edits. In Plan mode only read-only commands are accepted.",
            obj(json!({
                "command": {"type": "string", "description": "The command to run, written for the shell named in the Environment section."},
                "timeoutMs": {"type": "number", "description": "Timeout in milliseconds (max 600000)."}
            }), vec!["command"]),
        ),
        ToolSchema::new(
            "read_file",
            "Read a workspace file. Text is returned line by line; images, audio and PDFs are attached as multimodal content. Use offset and limit for large text files.",
            obj(json!({
                "path": {"type": "string", "description": "Relative path from the workspace root."},
                "offset": {"type": "number", "description": "1-based first line. Defaults to 1."},
                "limit": {"type": "number", "description": "Maximum lines. Defaults to 400."}
            }), vec!["path"]),
        ),
        ToolSchema::new(
            "list_files",
            "List files and folders below a workspace path.",
            obj(json!({
                "path": {"type": "string", "description": "Folder path. Defaults to the workspace root."},
                "depth": {"type": "number", "description": "Recursion depth, 1–8. Defaults to 3."}
            }), vec![]),
        ),
        ToolSchema::new(
            "grep",
            "Search workspace text with ripgrep. Returns matching file, line and text.",
            obj(json!({
                "pattern": {"type": "string", "description": "Regular expression or literal text."},
                "path": {"type": "string", "description": "Folder or file to search. Defaults to the workspace root."},
                "ignoreCase": {"type": "boolean", "description": "Case-insensitive search."},
                "maxResults": {"type": "number", "description": "Maximum matches. Defaults to 200."}
            }), vec!["pattern"]),
        ),
        ToolSchema::new(
            "write_file",
            "Create a file or replace its full contents. Prefer edit_file for small changes.",
            obj(json!({
                "path": {"type": "string", "description": "Relative file path."},
                "content": {"type": "string", "description": "Complete file content."}
            }), vec!["path", "content"]),
        ),
        ToolSchema::new(
            "edit_file",
            "Replace exact text in an existing workspace file. Use write_file to create a new file.",
            obj(json!({
                "path": {"type": "string", "description": "Relative file path."},
                "oldText": {"type": "string", "description": "Exact text to replace."},
                "newText": {"type": "string", "description": "Replacement text."},
                "replaceAll": {"type": "boolean", "description": "Replace every occurrence. Defaults to false."}
            }), vec!["path", "oldText", "newText"]),
        ),
        ToolSchema::new(
            "rewrite_file",
            "Replace the complete contents of an existing file. Use when most of the file changes.",
            obj(json!({
                "path": {"type": "string", "description": "Relative file path."},
                "content": {"type": "string", "description": "The new complete file content."}
            }), vec!["path", "content"]),
        ),
        ToolSchema::new(
            "web_search",
            "Search the web for current information. Returns titles, URLs and snippets. Cite URLs you use.",
            obj(json!({
                "query": {"type": "string", "description": "Search query."}
            }), vec!["query"]),
        ),
        ToolSchema::new(
            "read_url",
            "Read a public web page as plain text.",
            obj(json!({
                "url": {"type": "string", "description": "The http(s) URL to read."}
            }), vec!["url"]),
        ),
        ToolSchema::new(
            "git",
            "Inspect or change git state. In Plan mode only status, diff, log, show and branch are accepted.",
            obj(json!({
                "action": {"type": "string", "enum": ["status", "diff", "log", "show", "branch", "add", "commit", "init", "checkout"]},
                "path": {"type": "string", "description": "Limit diff to this file."},
                "staged": {"type": "boolean", "description": "Diff the staged changes."},
                "ref": {"type": "string", "description": "Commit or ref for show."},
                "limit": {"type": "number", "description": "Log limit."},
                "paths": {"type": "array", "items": {"type": "string"}, "description": "Files to stage."},
                "message": {"type": "string", "description": "Commit message."},
                "branch": {"type": "string", "description": "Branch to create or check out."},
                "create": {"type": "boolean", "description": "Create a new branch. Defaults to true."}
            }), vec!["action"]),
        ),
        ToolSchema::new(
            "subagent",
            "Delegate a focused, read-only investigation to a subagent that works in its own context and returns a concise report. Types: \"explore\" (read-only investigation), \"research\" (web research), \"review\" (code review). Give it a complete, self-contained task.",
            obj(json!({
                "task": {"type": "string", "description": "The specific question or investigation. Be precise about what the report must contain."},
                "context": {"type": "string", "description": "Optional context: files to start from, what is already known, constraints."},
                "type": {"type": "string", "enum": ["explore", "research", "review"], "description": "explore (default), research or review."}
            }), vec!["task"]),
        ),
        ToolSchema::new(
            "skill",
            "Load an installed skill by name. With only `name` it returns the skill's SKILL.md instructions and the list of bundled files. Pass `file` to read one bundled file.",
            obj(json!({
                "name": {"type": "string", "description": "Skill name from the Skills list in the system prompt."},
                "file": {"type": "string", "description": "Optional bundled file to read, relative to the skill folder."}
            }), vec!["name"]),
        ),
        ToolSchema::new(
            "ask_question",
            "Ask the user one or more multiple-choice questions and wait for the answers. Use it to clarify an ambiguous request, choose between approaches, or confirm a decision. You may ask up to 8 questions; each has 2–6 options and an optional `header`. The interface adds a free-text field automatically, so never add an \"Other\" option. Works in Plan mode too.",
            obj(json!({
                "questions": {
                    "type": "array",
                    "description": "The questions to show together, in order (1–8).",
                    "items": {
                        "type": "object",
                        "properties": {
                            "question": {"type": "string", "description": "The full question, ending with a question mark."},
                            "header": {"type": "string", "description": "Very short tab title for this question (max 24 characters)."},
                            "multiSelect": {"type": "boolean", "description": "True when the user may pick more than one option."},
                            "options": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "label": {"type": "string", "description": "Short choice text (1–5 words)."},
                                        "description": {"type": "string", "description": "Optional small comment shown under the choice."}
                                    },
                                    "required": ["label"]
                                }
                            }
                        },
                        "required": ["question", "options"]
                    }
                }
            }), vec!["questions"]),
        ),
        ToolSchema::new(
            "todo_write",
            "Create and update a task list for the current job so the user can follow your plan. Each call sends the COMPLETE list and replaces the previous one. At most one item may be in_progress. Mark items completed as you finish them. Works in Plan mode too.",
            obj(json!({
                "todos": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "content": {"type": "string", "description": "Short, concrete task in the imperative."},
                            "status": {"type": "string", "enum": ["pending", "in_progress", "completed"]}
                        },
                        "required": ["content", "status"]
                    }
                }
            }), vec!["todos"]),
        ),
    ]
}

/// The read-only tools Plan mode still allows, plus shell/git/subagent.
pub fn read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "read_file"
            | "list_files"
            | "grep"
            | "web_search"
            | "read_url"
            | "ask_question"
            | "todo_write"
            | "skill"
    )
}

pub fn tool_allowed_in_mode(name: &str, mode: crate::model::types::AgentMode) -> bool {
    if !mode.is_plan() {
        return true;
    }
    read_only_tool(name) || matches!(name, "shell" | "git" | "subagent")
}

/// Build the tool list for a request: enabled built-ins, MCP tools and extra
/// extension tools, filtered by mode.
pub fn tool_schemas(
    settings: &AppSettings,
    mode: crate::model::types::AgentMode,
    mcp_servers: &[crate::model::types::McpServer],
    extra: &[ToolSchema],
) -> Vec<ToolSchema> {
    let mut out = Vec::new();
    for tool in builtin_tools() {
        if !tool_allowed_in_mode(&tool.name, mode) {
            continue;
        }
        if !settings.tool_enabled(&tool.name) {
            continue;
        }
        out.push(tool);
    }
    for server in mcp_servers.iter().filter(|server| server.is_usable()) {
        for tool in &server.tools {
            if server.disabled_tools.contains(&tool.name) {
                continue;
            }
            let name = format!("mcp__{}__{}", server.id, tool.name);
            out.push(ToolSchema::new(
                &name,
                &tool.description,
                if tool.input_schema.is_null() {
                    json!({"type": "object", "properties": {}})
                } else {
                    tool.input_schema.clone()
                },
            ));
        }
    }
    for tool in extra {
        if tool_allowed_in_mode(&tool.name, mode) {
            out.push(tool.clone());
        }
    }
    out
}
