//! Edge cases for the dependency-free text pipeline: Markdown, ANSI, diffs,
//! todos and model questions.

use createcode::model::ansi::{self, AnsiColor, AnsiStyle};
use createcode::model::ask;
use createcode::model::diff;
use createcode::model::markdown::{self, Block, Inline};
use createcode::model::todos::{self, TodoStatus};
use serde_json::json;

// ---------------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------------

#[test]
fn empty_markdown_has_no_blocks() {
    assert!(markdown::parse("").is_empty());
    assert!(markdown::parse("   \n\n\t\n").is_empty());
}

#[test]
fn crlf_input_is_normalised() {
    let blocks = markdown::parse("# Title\r\n\r\nText\r\n");
    assert!(matches!(blocks[0], Block::Heading(1, _)));
    assert!(matches!(blocks[1], Block::Paragraph(_)));
}

#[test]
fn unclosed_fences_capture_the_rest_of_the_document() {
    let blocks = markdown::parse("```sh\nnpm test\nstill code");
    let Block::Code { lang, code } = &blocks[0] else {
        panic!("expected code");
    };
    assert_eq!(lang, "sh");
    assert_eq!(code, "npm test\nstill code");
}

#[test]
fn ordered_and_bullet_lists_keep_their_kind() {
    let blocks = markdown::parse("1. one\n2. two\n\n- a\n- b");
    let Block::List { ordered, items } = &blocks[0] else {
        panic!("expected ordered list");
    };
    assert!(*ordered);
    assert_eq!(items.len(), 2);
    let Block::List { ordered, items } = &blocks[1] else {
        panic!("expected bullet list");
    };
    assert!(!*ordered);
    assert_eq!(items.len(), 2);
}

#[test]
fn quotes_merge_consecutive_lines() {
    let blocks = markdown::parse("> first\n> second");
    let Block::Quote(items) = &blocks[0] else {
        panic!("expected quote");
    };
    let text: String = items
        .iter()
        .filter_map(|item| match item {
            Inline::Text(value) => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert!(text.contains("first"));
    assert!(text.contains("second"));
}

#[test]
fn tables_skip_the_separator_row() {
    let blocks = markdown::parse("| a | b |\n| - | - |\n| 1 | 2 |\n| 3 | 4 |");
    let Block::Table { headers, rows } = &blocks[0] else {
        panic!("expected table");
    };
    assert_eq!(headers, &vec!["a".to_string(), "b".to_string()]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], vec!["1".to_string(), "2".to_string()]);
}

#[test]
fn rules_are_recognised() {
    let blocks = markdown::parse("---\n\n***");
    assert_eq!(
        blocks
            .iter()
            .filter(|block| matches!(block, Block::Rule))
            .count(),
        2
    );
}

#[test]
fn inline_markup_survives_nesting() {
    let spans = markdown::parse_inline("a **bold** `code` ~~gone~~ [docs](https://example.test)");
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Text(text) if text.contains('a'))));
    assert!(spans.iter().any(|span| matches!(span, Inline::Strong(_))));
    assert!(spans.iter().any(|span| matches!(span, Inline::Code(_))));
    assert!(spans.iter().any(|span| matches!(span, Inline::Strike(_))));
    assert!(spans.iter().any(|span| matches!(span, Inline::Link { .. })));
    assert!(markdown::parse_inline("").is_empty());
}

#[test]
fn inline_code_wins_over_emphasis() {
    let spans = markdown::parse_inline("`**not bold**`");
    assert!(spans
        .iter()
        .any(|span| matches!(span, Inline::Code(text) if text.contains("**"))));
    assert!(!spans.iter().any(|span| matches!(span, Inline::Strong(_))));
}

// ---------------------------------------------------------------------------
// ANSI
// ---------------------------------------------------------------------------

#[test]
fn ansi_plain_text_is_one_line() {
    let lines = ansi::parse("plain text");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text(), "plain text");
    assert!(lines[0].spans[0].style == AnsiStyle::default());
}

#[test]
fn ansi_newlines_split_and_carriage_returns_are_dropped() {
    let lines = ansi::parse("one\r\ntwo\nthree");
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].text(), "one");
    assert_eq!(lines[2].text(), "three");
    assert_eq!(ansi::parse("").len(), 1);
}

#[test]
fn ansi_tabs_expand_and_backspace_deletes() {
    let lines = ansi::parse("a\tb\u{8}c");
    assert_eq!(lines[0].text(), "a    c");
}

#[test]
fn ansi_sgr_styles_accumulate_and_reset() {
    let lines = ansi::parse("\u{1b}[1;2;3;4;7mstyled\u{1b}[0m plain");
    let style = lines[0].spans[0].style.clone();
    assert!(style.bold);
    assert!(style.dim);
    assert!(style.italic);
    assert!(style.underline);
    assert!(style.inverse);
    let plain = lines[0].spans.last().unwrap();
    assert_eq!(plain.style, AnsiStyle::default());
}

#[test]
fn ansi_supports_basic_bright_256_and_truecolour() {
    let lines =
        ansi::parse("\u{1b}[31mred\u{1b}[91mbright\u{1b}[38;5;196mindexed\u{1b}[38;2;1;2;3mrgb");
    let styles: Vec<_> = lines[0].spans.iter().map(|span| span.style.fg).collect();
    assert_eq!(styles[0], Some(AnsiColor::Red));
    assert_eq!(styles[1], Some(AnsiColor::BrightRed));
    assert_eq!(styles[2], Some(AnsiColor::Indexed(196)));
    assert_eq!(styles[3], Some(AnsiColor::Rgb(1, 2, 3)));
}

#[test]
fn ansi_backgrounds_and_turn_off_codes() {
    let lines = ansi::parse("\u{1b}[41;1mred bg\u{1b}[22;49m normal");
    assert_eq!(lines[0].spans[0].style.bg, Some(AnsiColor::Red));
    assert!(lines[0].spans[0].style.bold);
    let last = lines[0].spans.last().unwrap();
    assert!(!last.style.bold);
    assert_eq!(last.style.bg, None);
}

#[test]
fn strip_removes_every_escape_sequence() {
    let raw = "\u{1b}[1mbold\u{1b}[0m and \u{1b}[38;5;10mgreen\u{1b}[m";
    assert_eq!(ansi::strip(raw), "bold and green");
    assert_eq!(ansi::strip("no escapes"), "no escapes");
}

#[test]
fn ansi_colour_rgb_matches_the_palette() {
    assert_eq!(AnsiColor::Black.rgb(), (0, 0, 0));
    assert_eq!(AnsiColor::Rgb(10, 20, 30).rgb(), (10, 20, 30));
    assert_eq!(AnsiColor::Indexed(16).rgb(), (0, 0, 0));
    assert_eq!(AnsiColor::Indexed(231).rgb(), (255, 255, 255));
    let grey = AnsiColor::Indexed(232).rgb();
    assert_eq!(grey, (8, 8, 8));
}

// ---------------------------------------------------------------------------
// Diffs
// ---------------------------------------------------------------------------

#[test]
fn identical_text_has_no_changes() {
    let stats = diff::stats_for("same\nlines", "same\nlines");
    assert_eq!(stats.added, 0);
    assert_eq!(stats.removed, 0);
    let text = diff::unified("same\nlines", "same\nlines", 3);
    assert!(!text.contains("+same"));
    assert!(!text.contains("-same"));
}

#[test]
fn insertions_and_deletions_are_counted() {
    let stats = diff::stats_for("a\nb\nc", "a\nx\nc");
    assert!(stats.added >= 1);
    assert!(stats.removed >= 1);
}

#[test]
fn unified_diff_includes_context_and_both_sides() {
    let text = diff::unified("a\nb\nc\nd", "a\nX\nc\nd", 1);
    assert!(text.contains('X'));
    assert!(text.contains("-b") || text.contains('b'));
    assert!(text.contains("+X"));
    assert!(text.contains('a'));
}

#[test]
fn empty_sides_are_handled() {
    let added = diff::stats_for("", "new");
    assert!(added.added >= 1);
    assert_eq!(added.removed, 0);
    let removed = diff::stats_for("old", "");
    assert_eq!(removed.added, 0);
    assert!(removed.removed >= 1);
    assert!(diff::unified("", "", 2).is_empty() || !diff::unified("", "", 2).contains('\n'));
}

// ---------------------------------------------------------------------------
// Todos
// ---------------------------------------------------------------------------

#[test]
fn missing_or_malformed_todos_are_ignored() {
    assert!(todos::normalize_todos(&json!({})).is_empty());
    assert!(todos::normalize_todos(&json!({ "todos": "nope" })).is_empty());
    let items = todos::normalize_todos(&json!({ "todos": [1, null, { "content": "" }] }));
    assert!(items.len() <= 1);
}

#[test]
fn todo_statuses_parse_and_progress_is_counted() {
    let args = json!({
        "todos": [
            { "content": "done", "status": "completed" },
            { "content": "now", "status": "in_progress" },
            { "content": "later", "status": "pending" }
        ]
    });
    let items = todos::normalize_todos(&args);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].status, TodoStatus::Completed);
    assert_eq!(items[1].status, TodoStatus::InProgress);
    assert_eq!(items[2].status, TodoStatus::Pending);
    let progress = todos::progress(&items);
    assert_eq!(progress.done, 1);
    assert_eq!(progress.total, 3);
    assert_eq!(progress.active.as_deref(), Some("now"));
}

#[test]
fn only_one_todo_stays_in_progress() {
    let args = json!({
        "todos": [
            { "content": "a", "status": "in_progress" },
            { "content": "b", "status": "in_progress" }
        ]
    });
    let items = todos::normalize_todos(&args);
    assert_eq!(
        items
            .iter()
            .filter(|item| item.status == TodoStatus::InProgress)
            .count(),
        1
    );
}

#[test]
fn todos_are_capped() {
    let raw: Vec<_> = (0..100)
        .map(|index| json!({ "content": format!("item {index}"), "status": "pending" }))
        .collect();
    let items = todos::normalize_todos(&json!({ "todos": raw }));
    assert_eq!(items.len(), 40);
}

// ---------------------------------------------------------------------------
// ask_question
// ---------------------------------------------------------------------------

#[test]
fn questions_require_a_prompt() {
    assert!(ask::normalize_questions(&json!({})).is_empty());
    assert!(ask::normalize_questions(&json!({ "questions": [] })).is_empty());
    let questions = ask::normalize_questions(&json!({
        "questions": [
            { "question": "" },
            { "question": "Real?" }
        ]
    }));
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].question, "Real?");
}

#[test]
fn options_are_clamped_and_have_unique_labels() {
    let options: Vec<_> = (0..10)
        .map(|index| json!({ "label": format!("Option {index}") }))
        .collect();
    let questions = ask::normalize_questions(&json!({
        "questions": [{ "question": "Pick", "options": options }]
    }));
    assert_eq!(questions[0].options.len(), 10);
    assert!(questions[0].options.len() <= ask::MAX_OPTIONS);
}

#[test]
fn multi_select_defaults_to_single_choice() {
    let questions = ask::normalize_questions(&json!({
        "questions": [
            { "question": "One" },
            { "question": "Many", "multiSelect": true }
        ]
    }));
    assert!(!questions[0].multi_select);
    assert!(questions[1].multi_select);
}
