//! The `ask_question` tool contract. Model arguments are untrusted, so both the
//! tool and its card normalise through these helpers.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_QUESTIONS: usize = 8;
pub const MAX_OPTIONS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskOption {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskQuestion {
    pub question: String,
    pub header: String,
    pub options: Vec<AskOption>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskAnswer {
    pub selected: Vec<String>,
    pub custom: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskResult {
    pub dismissed: bool,
    pub answers: Vec<AskAnswer>,
}

impl AskAnswer {
    pub fn is_complete(&self) -> bool {
        !self.selected.is_empty() || !self.custom.trim().is_empty()
    }
}

fn clip(value: Option<&Value>, max: usize) -> String {
    value
        .and_then(Value::as_str)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .map(|text| text.chars().take(max).collect())
        .unwrap_or_default()
}

fn first_string(item: &Value, keys: &[&str], max: usize) -> String {
    for key in keys {
        if let Some(value) = item.get(*key) {
            let text = clip(Some(value), max);
            if !text.is_empty() {
                return text;
            }
        }
    }
    String::new()
}

fn normalize_option(raw: &Value) -> Option<AskOption> {
    if let Some(text) = raw.as_str() {
        let label = clip(Some(&Value::String(text.to_string())), 140);
        return if label.is_empty() {
            None
        } else {
            Some(AskOption {
                label,
                description: String::new(),
            })
        };
    }
    if !raw.is_object() {
        return None;
    }
    let label = first_string(raw, &["label", "text", "value", "title"], 140);
    if label.is_empty() {
        return None;
    }
    Some(AskOption {
        label,
        description: first_string(raw, &["description", "comment", "detail", "hint"], 400),
    })
}

pub fn normalize_questions(args: &Value) -> Vec<AskQuestion> {
    let list: Vec<&Value> = if let Some(items) = args.get("questions").and_then(Value::as_array) {
        items.iter().collect()
    } else if args.get("question").and_then(Value::as_str).is_some() {
        vec![args]
    } else {
        Vec::new()
    };

    let mut out = Vec::new();
    for item in list.into_iter().take(MAX_QUESTIONS) {
        if !item.is_object() {
            continue;
        }
        let question = first_string(item, &["question", "prompt", "text"], 600);
        if question.is_empty() {
            continue;
        }
        let mut options: Vec<AskOption> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        if let Some(candidates) = item.get("options").and_then(Value::as_array) {
            for candidate in candidates {
                let Some(option) = normalize_option(candidate) else {
                    continue;
                };
                let key = option.label.to_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                options.push(option);
                if options.len() >= MAX_OPTIONS {
                    break;
                }
            }
        }
        out.push(AskQuestion {
            question,
            header: first_string(item, &["header", "title"], 24),
            options,
            multi_select: item.get("multiSelect").and_then(Value::as_bool) == Some(true)
                || item.get("multiple").and_then(Value::as_bool) == Some(true)
                || item.get("multi_select").and_then(Value::as_bool) == Some(true),
        });
    }
    out
}

/// The text the model reads back after the questions are answered.
pub fn format_answers(questions: &[AskQuestion], result: &AskResult) -> String {
    if result.dismissed {
        return "The user dismissed the questions without answering. Continue with your best judgment, or ask in plain text if you are truly blocked.".into();
    }
    let mut lines = vec![
        "The user answered your questions:".to_string(),
        String::new(),
    ];
    for (index, question) in questions.iter().enumerate() {
        let answer = result.answers.get(index).cloned().unwrap_or_default();
        let header = if question.header.is_empty() {
            String::new()
        } else {
            format!("[{}] ", question.header)
        };
        lines.push(format!("{}. {}{}", index + 1, header, question.question));
        if !answer.selected.is_empty() {
            lines.push(format!("   Selected: {}", answer.selected.join("; ")));
        }
        if !answer.custom.trim().is_empty() {
            lines.push(format!(
                "   {}: {}",
                if answer.selected.is_empty() {
                    "Wrote"
                } else {
                    "Also wrote"
                },
                answer.custom.trim()
            ));
        }
        if !answer.is_complete() {
            lines.push("   (no answer)".into());
        }
    }
    lines.push(String::new());
    lines.push("Continue with these answers. Do not ask the same questions again.".into());
    lines.join("\n")
}

/// Read the result stored on a finished tool message, tolerant of old data.
pub fn read_result(data: &Value, count: usize) -> Option<AskResult> {
    if !data.is_object() {
        return None;
    }
    let dismissed = data.get("dismissed").and_then(Value::as_bool)?;
    let raw = data.get("answers").and_then(Value::as_array)?;
    let mut answers = Vec::new();
    for index in 0..count {
        let entry = raw.get(index);
        answers.push(AskAnswer {
            selected: entry
                .and_then(|value| value.get("selected"))
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            custom: entry
                .and_then(|value| value.get("custom"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        });
    }
    Some(AskResult { dismissed, answers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_nested_questions_and_caps() {
        let args = json!({
            "questions": [
                {
                    "header": "Storage",
                    "question": "Where should data live?",
                    "multiSelect": true,
                    "options": ["SQLite", {"label": "Files", "description": "Plain JSON"}]
                },
                {"question": "   "}
            ]
        });
        let questions = normalize_questions(&args);
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].header, "Storage");
        assert!(questions[0].multi_select);
        assert_eq!(questions[0].options.len(), 2);
        assert_eq!(questions[0].options[1].description, "Plain JSON");
    }

    #[test]
    fn accepts_single_question_object() {
        let questions = normalize_questions(&json!({
            "question": "Pick one",
            "options": ["A", "a", "B"]
        }));
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].options.len(), 2);
    }

    #[test]
    fn formats_and_reads_answers() {
        let questions = vec![AskQuestion {
            question: "Pick".into(),
            header: "H".into(),
            options: vec![],
            multi_select: false,
        }];
        let result = AskResult {
            dismissed: false,
            answers: vec![AskAnswer {
                selected: vec!["A".into()],
                custom: "because".into(),
            }],
        };
        let text = format_answers(&questions, &result);
        assert!(text.contains("Selected: A"));
        assert!(text.contains("Also wrote: because"));

        let read = read_result(
            &json!({"dismissed": false, "answers": [{"selected": ["A"], "custom": "x"}]}),
            1,
        )
        .unwrap();
        assert_eq!(read.answers[0].selected, vec!["A".to_string()]);
    }

    #[test]
    fn dismissed_copy_is_explicit() {
        let text = format_answers(
            &[],
            &AskResult {
                dismissed: true,
                answers: vec![],
            },
        );
        assert!(text.contains("dismissed"));
    }
}
