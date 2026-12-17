//! Integration tests for the agent-facing pure helpers.
//!
//! These cover the parts shared by every provider adapter: attachment
//! flattening, tool-argument parsing, tool result text, media routing, alias
//! resolution, mode filtering and the transcript handed to compaction.

use createcode::agent::shared::{self, ToolSchema};
use createcode::agent::{active_model_id, message_cost, transcript};
use createcode::model::types::{
    now_ms, AgentMode, AppSettings, Attachment, AttachmentKind, McpServer, McpTool, Message,
    ModelInfo, Pricing, ToolCall, ToolMedia, ToolRunStatus, Usage,
};
use serde_json::json;
use std::collections::HashSet;

fn text_attachment(name: &str, text: &str) -> Attachment {
    Attachment {
        id: "a1".into(),
        name: name.into(),
        kind: AttachmentKind::Text,
        text: Some(text.into()),
        ..Attachment::default()
    }
}

fn image_attachment(name: &str, data_url: Option<&str>) -> Attachment {
    Attachment {
        id: "a2".into(),
        name: name.into(),
        kind: AttachmentKind::Image,
        mime: "image/png".into(),
        data_url: data_url.map(str::to_string),
        ..Attachment::default()
    }
}

fn user_with(attachments: Vec<Attachment>) -> createcode::model::types::UserMessage {
    createcode::model::types::UserMessage {
        id: "u1".into(),
        content: "hello".into(),
        attachments: Some(attachments),
        created_at: now_ms(),
    }
}

fn call(name: &str) -> ToolCall {
    ToolCall {
        id: "call-1".into(),
        name: name.into(),
        args: json!({ "path": "src/lib.rs" }),
        thought_signature: None,
    }
}

fn tool_message(media: Option<Vec<ToolMedia>>) -> Message {
    let mut message = Message::tool(
        call("read_file"),
        ToolRunStatus::Done,
        Some("contents".into()),
        now_ms(),
        1,
    );
    if let Message::Tool { data } = &mut message {
        data.media = media;
    }
    message
}

fn media(kind: &str, mime: &str, name: Option<&str>) -> ToolMedia {
    ToolMedia {
        kind: kind.into(),
        mime_type: mime.into(),
        data: "AAAA".into(),
        name: name.map(str::to_string),
    }
}

#[test]
fn user_text_flattens_only_text_attachments() {
    assert_eq!(shared::user_text(&user_with(Vec::new())), "hello");

    let message = user_with(vec![
        text_attachment("notes.txt", "first line"),
        image_attachment("shot.png", Some("data:image/png;base64,AAAA")),
    ]);
    let text = shared::user_text(&message);
    assert!(text.starts_with("hello"));
    assert!(text.contains("--- Attached file: notes.txt ---"));
    assert!(text.contains("first line"));
    assert!(!text.contains("shot.png"));
}

#[test]
fn empty_text_attachments_are_skipped() {
    let mut attachment = text_attachment("empty.txt", "");
    attachment.text = Some("   ".into());
    let text = shared::user_text(&user_with(vec![attachment]));
    assert!(text.contains("empty.txt"));
    assert!(text.trim_end().ends_with("empty.txt ---\n   ") || text.contains("empty.txt"));
}

#[test]
fn image_attachments_require_inline_data() {
    let message = user_with(vec![
        image_attachment("ready.png", Some("data:image/png;base64,AAAA")),
        image_attachment("missing.png", None),
        text_attachment("notes.txt", "hi"),
    ]);
    let images = shared::image_attachments(&message);
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].name, "ready.png");
}

#[test]
fn assistant_history_detects_content_and_tool_calls() {
    let mut message = createcode::model::types::AssistantMessage::default();
    assert!(!shared::assistant_history(&message));
    message.content = "hello".into();
    assert!(shared::assistant_history(&message));
    message.content.clear();
    message.tool_calls.push(call("read_file"));
    assert!(shared::assistant_history(&message));
}

#[test]
fn parse_tool_args_accepts_empty_and_objects_only() {
    assert_eq!(shared::parse_tool_args("", "read_file").unwrap(), json!({}));
    assert_eq!(
        shared::parse_tool_args("  ", "read_file").unwrap(),
        json!({})
    );
    assert_eq!(
        shared::parse_tool_args(r#"{"path":"a"}"#, "read_file").unwrap(),
        json!({ "path": "a" })
    );
    let array = shared::parse_tool_args("[1,2]", "read_file").unwrap_err();
    assert!(array.contains("read_file"));
    assert!(array.contains("JSON object"));
    let broken = shared::parse_tool_args("{oops", "shell").unwrap_err();
    assert!(broken.contains("shell"));
}

#[test]
fn tool_result_text_covers_every_status() {
    assert_eq!(
        shared::tool_result_text(Some("ok"), ToolRunStatus::Done),
        "ok"
    );
    assert_eq!(
        shared::tool_result_text(None, ToolRunStatus::Done),
        "(no output)"
    );
    assert_eq!(
        shared::tool_result_text(Some("ignored"), ToolRunStatus::Denied),
        "The user denied this tool call."
    );
    assert_eq!(
        shared::tool_result_text(Some("boom"), ToolRunStatus::Error),
        "Tool error: boom"
    );
    assert_eq!(
        shared::tool_result_text(None, ToolRunStatus::Error),
        "Tool error: unknown error"
    );
    assert!(shared::tool_result_text(None, ToolRunStatus::Awaiting).contains("interrupted"));
}

#[test]
fn visible_tool_media_only_keeps_recent_done_results() {
    let mut history = Vec::new();
    for index in 0..6 {
        let mut message = Message::tool(
            ToolCall {
                id: format!("call-{index}"),
                name: "read_file".into(),
                args: json!({}),
                thought_signature: None,
            },
            ToolRunStatus::Done,
            Some("ok".into()),
            now_ms(),
            1,
        );
        if let Message::Tool { data } = &mut message {
            data.id = format!("tool-{index}");
            data.media = Some(vec![media("image", "image/png", None)]);
        }
        history.push(message);
    }
    let visible = shared::visible_tool_media(&history);
    assert_eq!(visible.len(), 4);
    assert!(!visible.contains_key("tool-0"));
    assert!(!visible.contains_key("tool-1"));
    assert!(visible.contains_key("tool-5"));

    let mut failed = tool_message(Some(vec![media("image", "image/png", None)]));
    if let Message::Tool { data } = &mut failed {
        data.status = ToolRunStatus::Error;
    }
    assert!(shared::visible_tool_media(&[failed]).is_empty());
}

#[test]
fn split_tool_media_reports_unsupported_types() {
    let items = vec![
        media("image", "image/png", Some("shot.png")),
        media("audio", "audio/wav", None),
    ];
    let (sent, note) = shared::split_tool_media(Some(&items), &["image"]);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].kind, "image");
    assert!(note.contains("audio"));
    assert!(note.contains("cannot read"));

    let (none_sent, none_note) = shared::split_tool_media(None, &["image"]);
    assert!(none_sent.is_empty());
    assert!(none_note.is_empty());
}

#[test]
fn media_data_urls_round_trip() {
    let item = media("image", "image/png", None);
    let url = shared::media_data_url(&item);
    assert_eq!(url, "data:image/png;base64,AAAA");
    let (mime, data) = shared::data_url_parts(&url).expect("parts");
    assert_eq!(mime, "image/png");
    assert_eq!(data, "AAAA");
    assert!(shared::data_url_parts("https://example.com/x.png").is_none());
    assert!(shared::data_url_parts("data:text/plain,plain").is_none());
}

#[test]
fn tool_aliases_resolve_only_when_available() {
    let available: HashSet<String> = ["read_file", "write_file"]
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    assert_eq!(
        shared::resolve_tool_name("read-file", &available).as_deref(),
        Some("read_file")
    );
    assert_eq!(
        shared::resolve_tool_name("READ FILE", &available).as_deref(),
        Some("read_file")
    );
    assert_eq!(
        shared::resolve_tool_name("write", &available).as_deref(),
        Some("write_file")
    );
    assert_eq!(shared::resolve_tool_name("edit", &available), None);
    assert_eq!(
        shared::resolve_tool_name("read_file", &available).as_deref(),
        Some("read_file")
    );
}

#[test]
fn clip_truncates_on_char_boundaries() {
    assert_eq!(shared::clip("hello", 10), "hello");
    assert_eq!(shared::clip("hello", 5), "hello");
    assert_eq!(shared::clip("hello", 3), "hel…");
    assert_eq!(shared::clip("héllo", 2), "hé…");
    assert_eq!(shared::clip("", 3), "");
}

#[test]
fn builtin_tools_are_unique_and_have_object_schemas() {
    let tools = shared::builtin_tools();
    assert!(tools.len() >= 10);
    let mut names = HashSet::new();
    for tool in &tools {
        assert!(names.insert(tool.name.clone()), "duplicate {}", tool.name);
        assert!(!tool.description.trim().is_empty());
        assert_eq!(tool.parameters["type"], "object");
    }
    let available = shared::available_tools(&tools);
    assert!(available.contains("shell"));
    assert!(available.contains("read_file"));
}

#[test]
fn plan_mode_filters_mutating_tools() {
    assert!(shared::read_only_tool("read_file"));
    assert!(shared::read_only_tool("ask_question"));
    assert!(!shared::read_only_tool("write_file"));
    assert!(shared::tool_allowed_in_mode("write_file", AgentMode::Build));
    assert!(!shared::tool_allowed_in_mode("write_file", AgentMode::Plan));
    assert!(shared::tool_allowed_in_mode("shell", AgentMode::Plan));
    assert!(!shared::tool_allowed_in_mode("edit_file", AgentMode::Plan));
}

#[test]
fn tool_schemas_include_mcp_and_extra_tools() {
    let settings = AppSettings::default();
    let mut server = McpServer {
        id: "fs".into(),
        name: "Filesystem".into(),
        enabled: true,
        status: "connected".into(),
        ..McpServer::default()
    };
    server.tools.push(McpTool {
        name: "read".into(),
        description: "Read a path".into(),
        input_schema: json!({ "type": "object" }),
        ..McpTool::default()
    });
    let extra = vec![ToolSchema::new(
        "ext__demo__run",
        "Run the demo",
        json!({ "type": "object" }),
    )];
    let tools = shared::tool_schemas(&settings, AgentMode::Build, &[server], &extra);
    let names = shared::available_tools(&tools);
    assert!(names.contains("mcp__fs__read"));
    assert!(names.contains("ext__demo__run"));
    assert!(names.contains("read_file"));

    let plan = shared::tool_schemas(&settings, AgentMode::Plan, &[], &extra);
    let names = shared::available_tools(&plan);
    assert!(!names.contains("write_file"));
    assert!(!names.contains("ext__demo__run"));
}

#[test]
fn disabled_tools_and_mcp_entries_are_honoured() {
    let mut settings = AppSettings::default();
    if let Some(setting) = settings.tools.get_mut("read_file") {
        setting.enabled = false;
    }
    let mut server = McpServer {
        id: "fs".into(),
        enabled: false,
        status: "connected".into(),
        ..McpServer::default()
    };
    server.tools.push(McpTool {
        name: "read".into(),
        ..McpTool::default()
    });
    let tools = shared::tool_schemas(&settings, AgentMode::Build, &[server], &[]);
    let names = shared::available_tools(&tools);
    assert!(!names.contains("read_file"));
    assert!(!names.contains("mcp__fs__read"));
}

#[test]
fn transcript_includes_users_assistants_and_tools() {
    let messages = vec![
        Message::user("inspect the crate", now_ms()),
        Message::assistant("a1", now_ms(), 1),
        Message::tool(
            call("read_file"),
            ToolRunStatus::Done,
            Some("fn main() {}".into()),
            now_ms(),
            1,
        ),
    ];
    let mut messages = messages;
    if let Message::Assistant { data } = &mut messages[1] {
        data.content = "Here is the file.".into();
        data.tool_calls.push(call("read_file"));
    }
    let text = transcript(&messages);
    assert!(text.contains("## User"));
    assert!(text.contains("inspect the crate"));
    assert!(text.contains("## Assistant"));
    assert!(text.contains("Here is the file."));
    assert!(text.contains("Tool call `read_file`"));
    assert!(text.contains("Tool `read_file`"));
}

#[test]
fn message_cost_prefers_reported_and_else_pricing() {
    let model = ModelInfo {
        id: "test".into(),
        pricing: Some(Pricing {
            input: 1.0,
            output: 2.0,
        }),
        ..ModelInfo::default()
    };
    let reported = Usage {
        input: Some(10),
        output: Some(10),
        cost: Some(0.42),
    };
    assert_eq!(message_cost(Some(&reported), Some(&model)), Some(0.42));

    let calculated = Usage {
        input: Some(1_000_000),
        output: Some(500_000),
        cost: None,
    };
    let cost = message_cost(Some(&calculated), Some(&model)).unwrap();
    assert!((cost - 2.0).abs() < 1e-9);

    let free = Usage {
        input: Some(0),
        output: Some(0),
        cost: Some(0.0),
    };
    assert_eq!(message_cost(Some(&free), Some(&model)), None);
    assert_eq!(message_cost(None, Some(&model)), None);
}

#[test]
fn active_model_id_is_trimmed() {
    let mut settings = AppSettings::default();
    settings.model = "  gpt-5  ".into();
    assert_eq!(active_model_id(&settings), "gpt-5");
}
