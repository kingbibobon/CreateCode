//! Integration tests for conversation folding, context estimates and usage
//! analytics. Everything here is deterministic except the local timezone,
//! which the assertions avoid pinning down.

use createcode::model::conversation::{self, TurnSegment};
use createcode::model::types::{
    now_ms, ChatSession, Message, ModelInfo, ToolCall, ToolRunStatus, Usage,
};
use createcode::model::usage::{self, UsageRange};

const DAY: i64 = 86_400_000;

fn call(name: &str) -> ToolCall {
    ToolCall {
        id: format!("call-{name}"),
        name: name.into(),
        args: serde_json::json!({}),
        thought_signature: None,
    }
}

fn assistant(content: &str, input: u64, output: u64, cost: f64) -> Message {
    let mut message = Message::assistant("a1", now_ms(), 1);
    if let Message::Assistant { data } = &mut message {
        data.content = content.into();
        data.usage = Some(Usage {
            input: Some(input),
            output: Some(output),
            cost: Some(cost),
        });
        data.cost = Some(cost);
        data.model = Some("test-model".into());
    }
    message
}

fn session(id: &str, updated_at: i64, messages: Vec<Message>) -> ChatSession {
    ChatSession {
        id: id.into(),
        title: format!("Session {id}"),
        created_at: updated_at - 1_000,
        updated_at,
        messages,
        ..ChatSession::default()
    }
}

#[test]
fn turns_split_on_each_user_message() {
    let messages = vec![
        Message::user("first", now_ms()),
        assistant("one", 10, 5, 0.01),
        Message::user("second", now_ms()),
        assistant("two", 20, 8, 0.02),
    ];
    let turns = conversation::group_conversation_turns(&messages);
    assert_eq!(turns.len(), 2);
    assert_eq!(
        turns[0].user.as_ref().map(|user| user.content.as_str()),
        Some("first")
    );
    assert_eq!(
        turns[1].user.as_ref().map(|user| user.content.as_str()),
        Some("second")
    );
    assert_eq!(conversation::total_turn_usage(&turns[1]), (20, 8));
}

#[test]
fn tools_attach_to_the_latest_turn() {
    let messages = vec![
        Message::user("look", now_ms()),
        Message::tool(
            call("read_file"),
            ToolRunStatus::Done,
            Some("x".into()),
            now_ms(),
            1,
        ),
        assistant("done", 1, 1, 0.0),
    ];
    let turns = conversation::group_conversation_turns(&messages);
    assert_eq!(turns.len(), 1);
    let tools = turns[0].tools();
    assert_eq!(tools.len(), 1);
    assert!(matches!(turns[0].segments[0], TurnSegment::Tools(_)));
}

#[test]
fn assistant_rounds_with_only_tool_calls_are_hidden() {
    let mut tool_only = Message::assistant("a1", now_ms(), 1);
    if let Message::Assistant { data } = &mut tool_only {
        data.tool_calls.push(call("read_file"));
    }
    let messages = vec![
        Message::user("look", now_ms()),
        tool_only,
        Message::tool(call("read_file"), ToolRunStatus::Done, None, now_ms(), 1),
        assistant("final", 4, 2, 0.0),
    ];
    let turns = conversation::group_conversation_turns(&messages);
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].assistants().len(), 1);
    assert_eq!(turns[0].assistants()[0].content, "final");
    assert_eq!(turns[0].tools().len(), 1);
}

#[test]
fn leading_assistant_messages_start_a_turn_without_a_user() {
    let messages = vec![assistant("hello", 0, 0, 0.0)];
    let turns = conversation::group_conversation_turns(&messages);
    assert_eq!(turns.len(), 1);
    assert!(turns[0].user.is_none());
    assert_eq!(turns[0].assistants().len(), 1);
}

#[test]
fn last_assistant_id_skips_other_roles() {
    let messages = vec![
        Message::user("hi", now_ms()),
        assistant("one", 0, 0, 0.0),
        Message::tool(call("read_file"), ToolRunStatus::Done, None, now_ms(), 1),
    ];
    let id = conversation::last_assistant_id(&messages).unwrap();
    assert_eq!(id, "a1");
    assert!(conversation::last_assistant_id(&[]).is_none());
}

#[test]
fn token_formatting_is_compact() {
    assert_eq!(conversation::format_tokens(0), "0");
    assert_eq!(conversation::format_tokens(999), "999");
    assert_eq!(conversation::format_tokens(1_500), "1.5k");
    assert_eq!(conversation::format_tokens(10_000), "10k");
    assert_eq!(conversation::format_tokens(1_500_000), "1.5M");
    assert_eq!(conversation::format_tokens(10_000_000), "10M");
}

#[test]
fn assistant_meta_lines_use_usage_then_estimates() {
    let mut message = createcode::model::types::AssistantMessage::default();
    message.content = "hello".into();
    message.usage = Some(Usage {
        input: Some(1_500),
        output: Some(400),
        cost: None,
    });
    message.duration_ms = Some(1_500);
    let line = conversation::assistant_meta_line(&message, false);
    assert!(line.contains("1.5k in"));
    assert!(line.contains("400 out"));
    assert!(line.contains("1.5s"));

    message.usage = None;
    let estimate = conversation::assistant_meta_line(&message, true);
    assert!(estimate.starts_with('~'));
    assert!(estimate.contains("out"));
    message.duration_ms = None;
    assert!(conversation::assistant_meta_line(&message, false).is_empty());
}

#[test]
fn context_usage_respects_the_model_limit() {
    let model = ModelInfo {
        id: "small".into(),
        context: Some(1_000),
        ..ModelInfo::default()
    };
    let messages = vec![Message::user("x".repeat(5_000), now_ms())];
    let (used, limit, percent) = conversation::get_context_usage(&messages, Some(&model));
    assert_eq!(limit, 1_000);
    assert!(used > 2_000);
    assert_eq!(percent, 100);
    assert_eq!(conversation::context_limit(Some(&model)), 1_000);
    assert_eq!(conversation::context_limit(None), 128_000);
}

#[test]
fn auto_compaction_triggers_near_the_limit() {
    let small = ModelInfo {
        id: "small".into(),
        context: Some(1_000),
        ..ModelInfo::default()
    };
    let large = ModelInfo {
        id: "large".into(),
        context: Some(1_000_000),
        ..ModelInfo::default()
    };
    let heavy = vec![Message::user("x".repeat(10_000), now_ms())];
    let light = vec![Message::user("hi", now_ms())];
    assert!(conversation::should_auto_compact(&heavy, Some(&small)));
    assert!(!conversation::should_auto_compact(&light, Some(&large)));
}

#[test]
fn usage_ranges_have_stable_labels() {
    assert_eq!(UsageRange::All.as_str(), "all");
    assert_eq!(UsageRange::Days30.label(), "30d");
    assert_eq!(UsageRange::Days7.label(), "7d");
    let now = now_ms();
    assert_eq!(usage::range_cutoff(UsageRange::All, now), 0);
    let start = usage::start_of_day(now);
    assert_eq!(usage::range_cutoff(UsageRange::Days7, now), start - 6 * DAY);
    assert_eq!(
        usage::range_cutoff(UsageRange::Days30, now),
        start - 29 * DAY
    );
}

#[test]
fn empty_usage_is_safe() {
    let stats = usage::compute_usage(&[], UsageRange::All, now_ms());
    assert_eq!(stats.sessions, 0);
    assert_eq!(stats.messages, 0);
    assert_eq!(stats.tokens, 0);
    assert_eq!(stats.cost, 0.0);
    assert_eq!(stats.peak_hour, "—");
    assert_eq!(stats.favorite_model, "—");
    assert_eq!(stats.heatmap.len(), 182);
}

#[test]
fn usage_aggregates_and_ranks_models() {
    let now = now_ms();
    let mut first = session(
        "s1",
        now,
        vec![
            Message::user("hi", now),
            assistant("hello there", 100, 50, 0.02),
        ],
    );
    if let Message::Assistant { data } = &mut first.messages[1] {
        data.model = Some("alpha".into());
    }
    let mut second = session(
        "s2",
        now - DAY,
        vec![
            Message::user("again", now - DAY),
            assistant("reply", 10, 10, 0.01),
            assistant("more", 10, 10, 0.01),
        ],
    );
    for message in &mut second.messages {
        if let Message::Assistant { data } = message {
            data.model = Some("beta".into());
        }
    }
    let stats = usage::compute_usage(&[first, second], UsageRange::All, now);
    assert_eq!(stats.sessions, 2);
    assert_eq!(stats.messages, 5);
    assert!((stats.cost - 0.04).abs() < 1e-9);
    // `alpha` produced 150 tokens, `beta` only 40, so ranking is by tokens.
    assert_eq!(stats.favorite_model, "alpha");
    assert!(stats.favorite_share > 0 && stats.favorite_share <= 100);
    assert_eq!(stats.models.len(), 2);
    assert_eq!(stats.models[0].model, "alpha");
    assert!(stats.busiest_day >= 1);
    assert_ne!(stats.peak_hour, "—");
}

#[test]
fn ranges_filter_sessions_and_messages_by_time() {
    let now = now_ms();
    let fresh = session(
        "fresh",
        now,
        vec![Message::user("new", now), assistant("ok", 1, 1, 0.01)],
    );
    let old = session(
        "old",
        now - 20 * DAY,
        vec![
            Message::user("old", now - 20 * DAY),
            assistant("older", 1, 1, 0.05),
        ],
    );
    let week = usage::compute_usage(&[fresh.clone(), old.clone()], UsageRange::Days7, now);
    assert_eq!(week.sessions, 1);
    assert_eq!(week.messages, 2);

    let month = usage::compute_usage(&[fresh, old], UsageRange::Days30, now);
    assert_eq!(month.sessions, 2);
    assert_eq!(month.messages, 4);
}

#[test]
fn credit_formatting_has_three_buckets() {
    assert_eq!(usage::format_credits(0.0), "—");
    assert_eq!(usage::format_credits(-1.0), "—");
    assert_eq!(usage::format_credits(0.0012), "0.0012");
    assert_eq!(usage::format_credits(0.125), "0.125");
    assert_eq!(usage::format_credits(2.5), "2.50");
}

#[test]
fn usage_helpers_match_conversation_helpers() {
    assert_eq!(usage::format_tokens(1_500), "1.5k");
    assert_eq!(
        usage::short_model_name("vendor/model"),
        "vendor/model".split('/').next_back().unwrap()
    );
    assert_eq!(usage::day_key(now_ms()).len(), 10);
}
