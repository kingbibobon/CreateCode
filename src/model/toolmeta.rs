//! Human labels, icons and approval copy for tools.

pub fn label(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("mcp__") {
        return format!("MCP · {}", rest.replace("__", " / "));
    }
    if let Some(rest) = name.strip_prefix("ext__") {
        return format!("Extension · {}", rest.replace("__", " / "));
    }
    match name {
        "shell" => "Shell".into(),
        "read_file" => "Read file".into(),
        "list_files" => "List files".into(),
        "write_file" => "Write file".into(),
        "edit_file" => "Edit file".into(),
        "rewrite_file" => "Rewrite file".into(),
        "grep" => "Search".into(),
        "web_search" => "Web search".into(),
        "read_url" => "Read URL".into(),
        "git" => "Git".into(),
        "subagent" => "Subagent".into(),
        "skill" => "Skill".into(),
        "ask_question" => "Question".into(),
        "todo_write" => "Todos".into(),
        other => other.replace('_', " "),
    }
}

pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "read_file"
            | "list_files"
            | "grep"
            | "web_search"
            | "read_url"
            | "ask_question"
            | "todo_write"
    )
}

pub fn is_mutating(name: &str) -> bool {
    matches!(
        name,
        "shell" | "write_file" | "edit_file" | "rewrite_file" | "git"
    )
}

pub fn approval_copy(name: &str) -> &'static str {
    match name {
        "shell" => "CreateCode wants to run this command in the open workspace.",
        "write_file" => "CreateCode wants to create or overwrite this file on disk.",
        "edit_file" | "rewrite_file" => "CreateCode wants to change this file on disk.",
        "git" => "CreateCode wants to change the Git state of this repository.",
        "subagent" => "CreateCode wants to start a read-only subagent to investigate.",
        "skill" => "CreateCode wants to load an installed skill.",
        "ask_question" => "CreateCode wants to ask you a question.",
        _ => "CreateCode wants to run this tool.",
    }
}

pub fn glyph(name: &str) -> &'static str {
    match name {
        "shell" => "⌘",
        "read_file" => "▤",
        "list_files" => "☰",
        "write_file" | "edit_file" | "rewrite_file" => "✎",
        "grep" | "web_search" | "read_url" => "⌕",
        "git" => "⑂",
        "subagent" => "◈",
        "skill" => "◆",
        "ask_question" => "?",
        "todo_write" => "☑",
        other if other.starts_with("mcp__") => "⬡",
        other if other.starts_with("ext__") => "⬢",
        _ => "•",
    }
}

pub fn status_label(status: crate::model::types::ToolRunStatus) -> &'static str {
    use crate::model::types::ToolRunStatus;
    match status {
        ToolRunStatus::Running => "Running",
        ToolRunStatus::Done => "Done",
        ToolRunStatus::Error => "Failed",
        ToolRunStatus::Denied => "Denied",
        ToolRunStatus::Awaiting => "Needs approval",
    }
}

pub fn duration_label(ms: Option<u64>) -> String {
    match ms {
        None => String::new(),
        Some(value) if value < 1000 => format!("{value}ms"),
        Some(value) => format!("{:.1}s", value as f64 / 1000.0),
    }
}
