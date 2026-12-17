//! Integration tests for the pure presentation/domain model.
//!
//! They run without a window: nothing here touches the daemon or Iced's
//! runtime, which keeps the suite fast and deterministic.

use createcode::model::ansi;
use createcode::model::ask;
use createcode::model::conversation;
use createcode::model::diff;
use createcode::model::markdown::{self, Block, Inline};
use createcode::model::providers;
use createcode::model::todos;
use createcode::model::toolmeta;
use createcode::model::types::{
    now_ms, title_from_text, AgentMode, AppSettings, ChatSession, Message, ToolCall, ToolRunStatus,
    Usage,
};
use createcode::model::usage::{self, UsageRange};
use serde_json::json;

fn assistant_with_usage(content: &str, input: u64, output: u64) -> Message {
    let mut message = Message::assistant("a1", now_ms(), 1);
    if let Message::Assistant { data } = &mut message {
        data.content = content.to_string();
        data.usage = Some(Usage {
            input: Some(input),
            output: Some(output),
            cost: Some(0.01),
        });
        data.model = Some("test-model".into());
    }
    message
}

#[test]
fn markdown_parses_the_core_blocks() {
    let source = "# Title\n\nHello **world** and `code`.\n\n```rust\nfn main() {}\n```\n\n- one\n- two\n\n> quote\n\n| a | b |\n| - | - |\n| 1 | 2 |";
    let blocks = markdown::parse(source);
    assert!(matches!(blocks[0], Block::Heading(1, _)));
    let has_paragraph = blocks
        .iter()
        .any(|block| matches!(block, Block::Paragraph(_)));
    let has_code = blocks
        .iter()
        .any(|block| matches!(block, Block::Code { lang, .. } if lang == "rust"));
    let has_list = blocks
        .iter()
        .any(|block| matches!(block, Block::List { ordered: false, .. }));
    assert!(has_paragraph && has_code && has_list);
    assert!(blocks.iter().any(|block| matches!(block, Block::Quote(_))));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, Block::Table { .. })));
}

#[test]
fn markdown_inline_styles_are_recognised() {
    let spans =
        markdown::parse_inline("plain **bold** *italic* `code` ~~gone~~ [link](https://x.dev)");
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Strong(text) if text == "bold")));
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Emphasis(text) if text == "italic")));
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Code(text) if text == "code")));
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Strike(text) if text == "gone")));
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Link { url, .. } if url == "https://x.dev")));
}

#[test]
fn ansi_strips_and_parses_colours() {
    assert_eq!(ansi::strip("\u{1b}[31mred\u{1b}[0m"), "red");
    let lines = ansi::parse("\u{1b}[32mok\u{1b}[0m plain");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text(), "ok plain");
    assert!(lines[0].spans[0].style.fg.is_some());
}

#[test]
fn diff_stats_count_added_and_removed_lines() {
    let stats = diff::stats_for("same\nold\n", "same\nnew\nextra\n");
    assert!(stats.added >= 1);
    assert!(stats.removed >= 1);
    let unified = diff::unified("a\nb\nc", "a\nx\nc", 1);
    assert!(unified.contains("-b") || unified.contains('b'));
    assert!(unified.contains("+x"));
}

#[test]
fn todo_normalisation_keeps_one_in_progress_item() {
    let args = json!({
        "todos": [
            { "content": "first", "status": "in_progress" },
            { "content": "second", "status": "in_progress" },
            { "content": "third", "status": "completed" }
        ]
    });
    let items = todos::normalize_todos(&args);
    assert_eq!(items.len(), 3);
    assert_eq!(
        items
            .iter()
            .filter(|item| item.status == todos::TodoStatus::InProgress)
            .count(),
        1
    );
    let progress = todos::progress(&items);
    assert_eq!(progress.done, 1);
    assert_eq!(progress.total, 3);
}

#[test]
fn ask_questions_are_clamped_and_normalised() {
    let args = json!({
        "questions": [
            {
                "header": "Pick",
                "question": "Which database?",
                "options": [{ "label": "SQLite" }, { "label": "Postgres", "description": "server" }],
                "multiSelect": true
            },
            { "question": "Anything else?" }
        ]
    });
    let questions = ask::normalize_questions(&args);
    assert_eq!(questions.len(), 2);
    assert_eq!(questions[0].question, "Which database?");
    assert_eq!(questions[0].options.len(), 2);
    assert!(questions[0].multi_select);
    assert!(!questions[1].multi_select);
}

#[test]
fn provider_metadata_matches_the_adapter_contract() {
    assert_eq!(providers::provider_name("openai"), "OpenAI");
    assert!(providers::provider_exists("anthropic"));
    assert!(!providers::provider_exists("nope"));
    assert_eq!(
        providers::api_kind_for("anthropic", "claude", None),
        "anthropic"
    );
    assert_eq!(
        providers::api_kind_for("google", "gemini-2.5-pro", None),
        "gemini"
    );
    assert_eq!(providers::effort_label("xhigh"), "Extra high");
    let settings = AppSettings::default();
    assert_eq!(providers::permission_mode(&settings.tools), "accept-edits");
}

#[test]
fn settings_sanitize_repairs_invalid_values() {
    let mut settings = AppSettings::default();
    settings.provider = "missing".into();
    settings.temperature = 9.0;
    settings.chat_font_size = 99.0;
    settings.theme = "neon".into();
    let settings = settings.sanitize();
    assert_eq!(settings.provider, "openai");
    assert!(settings.temperature <= 2.0);
    assert!(settings.chat_font_size <= 22.0);
    assert_eq!(settings.theme, "system");
}

#[test]
fn tool_labels_cover_builtins_and_mcp() {
    assert_eq!(toolmeta::label("read_file"), "Read file");
    assert_eq!(toolmeta::label("mcp__fs__read"), "MCP · fs / read");
    assert_eq!(
        toolmeta::label("ext__theme__apply"),
        "Extension · theme / apply"
    );
    assert_eq!(
        toolmeta::status_label(ToolRunStatus::Awaiting),
        "Needs approval"
    );
    assert_eq!(toolmeta::duration_label(Some(1500)), "1.5s");
}

#[test]
fn conversation_folds_tool_rounds_into_the_user_turn() {
    let call = ToolCall {
        id: "call-1".into(),
        name: "read_file".into(),
        args: json!({ "path": "src/lib.rs" }),
        thought_signature: None,
    };
    let messages = vec![
        Message::user("look at the crate", now_ms()),
        assistant_with_usage("Here is the file.", 120, 40),
        Message::tool(
            call,
            ToolRunStatus::Done,
            Some("contents".into()),
            now_ms(),
            1,
        ),
    ];
    let turns = conversation::group_conversation_turns(&messages);
    assert_eq!(turns.len(), 1);
    assert_eq!(
        turns[0].user.as_ref().map(|user| user.content.as_str()),
        Some("look at the crate")
    );
    assert_eq!(turns[0].assistants().len(), 1);
    assert_eq!(turns[0].tools().len(), 1);
    let (input, output) = conversation::total_turn_usage(&turns[0]);
    assert_eq!((input, output), (120, 40));
}

#[test]
fn context_usage_reports_a_percentage() {
    let messages = vec![Message::user("hello", now_ms())];
    let (used, limit, percent) = conversation::get_context_usage(&messages, None);
    assert!(used > 0);
    assert!(limit > 0);
    assert!(percent <= 100);
    assert_eq!(conversation::format_tokens(1_500), "1.5k");
}

#[test]
fn usage_aggregates_sessions_and_models() {
    let now = now_ms();
    let mut session = ChatSession::default();
    session.id = "s1".into();
    session.title = "Test".into();
    session.updated_at = now;
    session.created_at = now;
    session.messages.push(Message::user("hi", now));
    let mut reply = assistant_with_usage("hello there", 2_000, 500);
    if let Message::Assistant { data } = &mut reply {
        data.model = Some("test-model".into());
        data.provider = Some("openai".into());
    }
    session.messages.push(reply);
    let stats = usage::compute_usage(&[session], UsageRange::All, now);
    assert_eq!(stats.sessions, 1);
    assert!(stats.messages >= 2);
    assert!(stats.tokens > 0);
    assert_eq!(stats.favorite_model, "test-model");
    assert_eq!(usage::short_model_name("test-model"), "test-model");
}

#[test]
fn message_serde_round_trips_flat_roles() {
    let message = Message::user("hi", 1_700_000_000_000);
    let value = serde_json::to_value(&message).unwrap();
    assert_eq!(
        value.get("role").and_then(|role| role.as_str()),
        Some("user")
    );
    let back: Message = serde_json::from_value(value).unwrap();
    assert_eq!(back.role(), "user");
}

#[test]
fn titles_and_modes_are_stable() {
    assert_eq!(
        title_from_text("Fix the failing test"),
        "Fix the failing test"
    );
    assert!(title_from_text("").starts_with("New conversation"));
    assert_eq!(AgentMode::Plan.as_str(), "plan");
    assert!(AgentMode::Plan.is_plan());
    assert_eq!(AgentMode::Plan.label(), "Plan");
}
