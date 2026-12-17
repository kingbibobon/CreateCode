//! Todo list normalisation for the `todo_write` tool.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
}

impl TodoStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value {
            "in_progress" => Self::InProgress,
            "completed" => Self::Completed,
            _ => Self::Pending,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Pending => "○",
            Self::InProgress => "◐",
            Self::Completed => "●",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub content: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, Default)]
pub struct TodoProgress {
    pub done: usize,
    pub total: usize,
    pub active: Option<String>,
}

pub fn normalize_todos(args: &Value) -> Vec<TodoItem> {
    let Some(raw) = args.get("todos").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in raw.iter().take(40) {
        let Some(object) = entry.as_object() else {
            continue;
        };
        let content = object
            .get("content")
            .and_then(Value::as_str)
            .map(|text| text.trim().chars().take(240).collect::<String>())
            .unwrap_or_default();
        if content.is_empty() {
            continue;
        }
        let status = object
            .get("status")
            .and_then(Value::as_str)
            .map(TodoStatus::from_str)
            .unwrap_or_default();
        items.push(TodoItem { content, status });
    }
    let mut seen_active = false;
    for item in items.iter_mut() {
        if item.status == TodoStatus::InProgress {
            if seen_active {
                item.status = TodoStatus::Pending;
            } else {
                seen_active = true;
            }
        }
    }
    items
}

pub fn progress(items: &[TodoItem]) -> TodoProgress {
    TodoProgress {
        done: items
            .iter()
            .filter(|item| item.status == TodoStatus::Completed)
            .count(),
        total: items.len(),
        active: items
            .iter()
            .find(|item| item.status == TodoStatus::InProgress)
            .map(|item| item.content.clone()),
    }
}

/// Short confirmation returned to the model after a successful write.
pub fn summary(items: &[TodoItem]) -> String {
    if items.is_empty() {
        return "Todo list cleared.".into();
    }
    let progress = progress(items);
    let mut out = format!(
        "Todo list updated: {}/{} completed.\n",
        progress.done, progress.total
    );
    for item in items {
        out.push_str(&format!("{} {}\n", item.status.symbol(), item.content));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_well_formed_items_only() {
        let items = normalize_todos(&json!({
            "todos": [
                {"content": "Read code", "status": "completed"},
                {"content": "  ", "status": "pending"},
                {"content": "Write fix", "status": "weird"},
                "nope"
            ]
        }));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].status, TodoStatus::Completed);
        assert_eq!(items[1].status, TodoStatus::Pending);
    }

    #[test]
    fn only_one_item_is_in_progress() {
        let items = normalize_todos(&json!({
            "todos": [
                {"content": "A", "status": "in_progress"},
                {"content": "B", "status": "in_progress"}
            ]
        }));
        assert_eq!(items[0].status, TodoStatus::InProgress);
        assert_eq!(items[1].status, TodoStatus::Pending);
        assert_eq!(progress(&items).active.as_deref(), Some("A"));
    }

    #[test]
    fn clips_long_content() {
        let long = "x".repeat(400);
        let items = normalize_todos(&json!({"todos": [{"content": long}]}));
        assert_eq!(items[0].content.chars().count(), 240);
    }
}
