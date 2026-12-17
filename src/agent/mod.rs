//! The agent loop: one assistant message per round, tool messages per call,
//! approvals, stop, usage/cost, sessions-dependent tools and subagents.
//!
//! Everything here runs on a blocking worker thread.  The UI talks to it
//! through [`TurnHost`] (approvals, questions, stop, events), which keeps the
//! loop testable and free of Iced types.

pub mod anthropic;
pub mod gemini;
pub mod openai;
pub mod openai_responses;
pub mod shared;

use crate::daemon::{self, DaemonError};
use crate::model::ask::{self, AskQuestion, AskResult};
use crate::model::conversation;
use crate::model::prompt;
use crate::model::providers;
use crate::model::todos::{self, TodoItem};
use crate::model::types::{
    new_id, now_ms, AgentMode, AppSettings, AssistantMessage, FileDiff, McpServer, Message,
    ModelInfo, ThinkingBlock, ToolCall, ToolMedia, ToolMessage, ToolRunStatus, Usage,
};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub use shared::ToolSchema;

const MAX_TOOL_OUTPUT: usize = 28_000;

// ---------------------------------------------------------------------------
// Events and host
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum AgentEvent {
    RoundStarted {
        session_id: String,
        round: u32,
    },
    AssistantStarted {
        session_id: String,
        message_id: String,
        round: u32,
    },
    AssistantText {
        session_id: String,
        message_id: String,
        delta: String,
    },
    AssistantReasoning {
        session_id: String,
        message_id: String,
        delta: String,
    },
    AssistantUsage {
        session_id: String,
        message_id: String,
        usage: Usage,
    },
    AssistantComplete {
        session_id: String,
        message: AssistantMessage,
    },
    ToolAdded {
        session_id: String,
        message: ToolMessage,
    },
    ToolUpdated {
        session_id: String,
        message: ToolMessage,
    },
    Todos {
        session_id: String,
        items: Vec<TodoItem>,
    },
    TurnFinished {
        session_id: String,
        stopped: bool,
        error: Option<String>,
    },
}

/// What the worker needs from the app: blocking approvals/questions, a stop
/// flag and a sink for events.
pub trait TurnHost: Send + Sync {
    fn stopped(&self, session_id: &str) -> bool;
    fn wait_approval(&self, session_id: &str, call: &ToolCall) -> bool;
    fn ask(&self, session_id: &str, call_id: &str, questions: &[AskQuestion]) -> AskResult;
    fn emit(&self, event: AgentEvent);
}

#[derive(Debug, Clone)]
pub struct TurnRequest {
    pub session_id: String,
    pub settings: AppSettings,
    pub model: Option<ModelInfo>,
    pub system: String,
    pub history: Vec<Message>,
    pub mcp_servers: Vec<McpServer>,
    pub extra_tools: Vec<ToolSchema>,
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Run a full turn until the model stops calling tools, errors or is stopped.
pub fn run_turn(request: TurnRequest, host: &dyn TurnHost) {
    let TurnRequest {
        ref session_id,
        ref settings,
        ref model,
        ref system,
        mut history,
        ref mcp_servers,
        ref extra_tools,
    } = request;
    let mode = settings.mode;
    let tools = shared::tool_schemas(settings, mode, mcp_servers, extra_tools);
    let mut round = 0u32;

    loop {
        if host.stopped(session_id) {
            host.emit(AgentEvent::TurnFinished {
                session_id: session_id.clone(),
                stopped: true,
                error: None,
            });
            return;
        }
        round += 1;
        host.emit(AgentEvent::RoundStarted {
            session_id: session_id.clone(),
            round,
        });
        let message_id = new_id("msg");
        host.emit(AgentEvent::AssistantStarted {
            session_id: session_id.clone(),
            message_id: message_id.clone(),
            round,
        });
        let started = Instant::now();

        let result = stream_with_retry(
            session_id,
            settings,
            model.as_ref(),
            system,
            &history,
            &tools,
            host,
            &message_id,
        );

        let mut assistant = AssistantMessage {
            id: message_id.clone(),
            model: Some(active_model_id(settings)),
            provider: Some(settings.provider.clone()),
            round,
            created_at: now_ms(),
            duration_ms: Some(started.elapsed().as_millis() as u64),
            ..AssistantMessage::default()
        };

        match result {
            Ok(value) => {
                assistant.content = value.content;
                assistant.reasoning = value.reasoning;
                assistant.thinking_blocks = if value.thinking_blocks.is_empty() {
                    None
                } else {
                    Some(value.thinking_blocks)
                };
                assistant.tool_calls = value.tool_calls.clone();
                assistant.usage = if value.usage.input.unwrap_or(0) > 0
                    || value.usage.output.unwrap_or(0) > 0
                    || value.usage.cost.unwrap_or(0.0) > 0.0
                {
                    Some(value.usage.clone())
                } else {
                    None
                };
                assistant.cost = message_cost(assistant.usage.as_ref(), model.as_ref());
                assistant.stopped = host.stopped(session_id);
                host.emit(AgentEvent::AssistantComplete {
                    session_id: session_id.clone(),
                    message: assistant.clone(),
                });
                history.push(Message::Assistant {
                    data: assistant.clone(),
                });

                if assistant.stopped || assistant.tool_calls.is_empty() {
                    host.emit(AgentEvent::TurnFinished {
                        session_id: session_id.clone(),
                        stopped: assistant.stopped,
                        error: None,
                    });
                    return;
                }

                let calls = assistant.tool_calls.clone();
                let mut stopped = false;
                for call in calls {
                    if host.stopped(session_id) {
                        let skipped = tool_message(&call, ToolRunStatus::Error, round);
                        let mut skipped = skipped;
                        skipped.result = Some("Stopped before the tool ran.".into());
                        host.emit(AgentEvent::ToolAdded {
                            session_id: session_id.clone(),
                            message: skipped.clone(),
                        });
                        history.push(Message::Tool { data: skipped });
                        stopped = true;
                        break;
                    }
                    let (message, was_stopped) = run_tool_call(
                        session_id,
                        settings,
                        model.as_ref(),
                        mode,
                        host,
                        &call,
                        round,
                    );
                    stopped = stopped || was_stopped;
                    history.push(Message::Tool {
                        data: message.clone(),
                    });
                }
                if stopped || host.stopped(session_id) {
                    host.emit(AgentEvent::TurnFinished {
                        session_id: session_id.clone(),
                        stopped: true,
                        error: None,
                    });
                    return;
                }
            }
            Err(problem) => {
                let stopped = host.stopped(session_id);
                assistant.stopped = stopped;
                assistant.error = if stopped { None } else { Some(problem.clone()) };
                host.emit(AgentEvent::AssistantComplete {
                    session_id: session_id.clone(),
                    message: assistant,
                });
                host.emit(AgentEvent::TurnFinished {
                    session_id: session_id.clone(),
                    stopped,
                    error: if stopped { None } else { Some(problem) },
                });
                return;
            }
        }
    }
}

fn stream_with_retry(
    session_id: &str,
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    system: &str,
    history: &[Message],
    tools: &[ToolSchema],
    host: &dyn TurnHost,
    message_id: &str,
) -> Result<shared::AdapterResult, String> {
    let mut attempt = 0u32;
    loop {
        let produced = AtomicBool::new(false);
        let result = stream_once(
            session_id, settings, model, system, history, tools, host, message_id, &produced,
        );
        match result {
            Ok(value) => return Ok(value),
            Err(problem) => {
                let transient = !produced.load(Ordering::Relaxed)
                    && attempt < 2
                    && is_transient(&problem)
                    && !host.stopped(session_id);
                if transient {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(400 * u64::from(attempt)));
                    continue;
                }
                return Err(problem);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stream_once(
    session_id: &str,
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    system: &str,
    history: &[Message],
    tools: &[ToolSchema],
    host: &dyn TurnHost,
    message_id: &str,
    produced: &AtomicBool,
) -> Result<shared::AdapterResult, String> {
    let stop = HostStop { host, session_id };
    let mut on_text = |delta: &str| {
        produced.store(true, Ordering::Relaxed);
        host.emit(AgentEvent::AssistantText {
            session_id: session_id.to_string(),
            message_id: message_id.to_string(),
            delta: delta.to_string(),
        });
    };
    let mut on_reasoning = |delta: &str| {
        produced.store(true, Ordering::Relaxed);
        host.emit(AgentEvent::AssistantReasoning {
            session_id: session_id.to_string(),
            message_id: message_id.to_string(),
            delta: delta.to_string(),
        });
    };
    let mut on_usage = |usage: &Usage| {
        host.emit(AgentEvent::AssistantUsage {
            session_id: session_id.to_string(),
            message_id: message_id.to_string(),
            usage: usage.clone(),
        });
    };
    let mut on_tool_calls = |_calls: &[ToolCall]| {
        produced.store(true, Ordering::Relaxed);
    };
    let request = shared::AdapterRequest {
        settings,
        model,
        history,
        system,
        tools,
        stop: &stop,
        on_text: &mut on_text,
        on_reasoning: &mut on_reasoning,
        on_usage: &mut on_usage,
        on_tool_calls: &mut on_tool_calls,
    };
    let kind = providers::api_kind_for(&settings.provider, &active_model_id(settings), model);
    match kind.as_str() {
        "anthropic" => anthropic::stream(request),
        "gemini" => gemini::stream(request),
        "openai-responses" => openai_responses::stream(request),
        _ => openai::stream(request),
    }
}

/// The agent's stop signal forwards to the host, so a stop can also abort a
/// blocked approval or question, not only the SSE reader.
struct HostStop<'a> {
    host: &'a dyn TurnHost,
    session_id: &'a str,
}

impl daemon::StopSignal for HostStop<'_> {
    fn stopped(&self) -> bool {
        self.host.stopped(self.session_id)
    }
}

fn is_transient(problem: &str) -> bool {
    let lower = problem.to_lowercase();
    [
        "429",
        "rate limit",
        "too many requests",
        "500",
        "502",
        "503",
        "504",
        "overloaded",
        "temporar",
        "connection",
        "timed out",
        "timeout",
        "lost the connection",
        "daemon_unreachable",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

// ---------------------------------------------------------------------------
// Tool execution
// ---------------------------------------------------------------------------

fn tool_message(call: &ToolCall, status: ToolRunStatus, round: u32) -> ToolMessage {
    ToolMessage {
        id: new_id("tool"),
        call: call.clone(),
        status,
        round,
        created_at: now_ms(),
        ..ToolMessage::default()
    }
}

fn run_tool_call(
    session_id: &str,
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    mode: AgentMode,
    host: &dyn TurnHost,
    call: &ToolCall,
    round: u32,
) -> (ToolMessage, bool) {
    if call.name == "ask_question" {
        return run_question(session_id, host, call, round);
    }

    let enabled = settings.tool_enabled(&call.name);
    if !enabled {
        let mut message = tool_message(call, ToolRunStatus::Error, round);
        message.result = Some("This tool is disabled in Settings → Tools.".into());
        host.emit(AgentEvent::ToolAdded {
            session_id: session_id.to_string(),
            message: message.clone(),
        });
        return (message, false);
    }

    let needs_approval = settings.approval_for(&call.name) == "ask";
    if needs_approval {
        let mut message = tool_message(call, ToolRunStatus::Awaiting, round);
        host.emit(AgentEvent::ToolAdded {
            session_id: session_id.to_string(),
            message: message.clone(),
        });
        let approved = host.wait_approval(session_id, call);
        if !approved {
            message.status = if host.stopped(session_id) {
                ToolRunStatus::Error
            } else {
                ToolRunStatus::Denied
            };
            message.result = Some(if host.stopped(session_id) {
                "Stopped before the tool ran.".into()
            } else {
                "You denied this tool call.".into()
            });
            host.emit(AgentEvent::ToolUpdated {
                session_id: session_id.to_string(),
                message: message.clone(),
            });
            return (message, host.stopped(session_id));
        }
        message.status = ToolRunStatus::Running;
        host.emit(AgentEvent::ToolUpdated {
            session_id: session_id.to_string(),
            message,
        });
    }

    let mut message = tool_message(call, ToolRunStatus::Running, round);
    host.emit(AgentEvent::ToolAdded {
        session_id: session_id.to_string(),
        message: message.clone(),
    });
    let started = Instant::now();
    let outcome = execute_tool(call, settings, model, mode, session_id, host);
    message.duration_ms = Some(started.elapsed().as_millis() as u64);
    match outcome {
        Ok(output) => {
            message.status = if output.denied {
                ToolRunStatus::Denied
            } else if output.is_error {
                ToolRunStatus::Error
            } else {
                ToolRunStatus::Done
            };
            message.result = Some(shared::clip(&output.output, MAX_TOOL_OUTPUT));
            message.media = if output.media.is_empty() {
                None
            } else {
                Some(output.media)
            };
            message.diff = output.diff;
            message.data = output.data;
        }
        Err(problem) => {
            message.status = ToolRunStatus::Error;
            message.result = Some(if host.stopped(session_id) {
                "Stopped.".into()
            } else {
                shared::clip(&problem, MAX_TOOL_OUTPUT)
            });
        }
    }
    host.emit(AgentEvent::ToolUpdated {
        session_id: session_id.to_string(),
        message: message.clone(),
    });
    (message, host.stopped(session_id))
}

fn run_question(
    session_id: &str,
    host: &dyn TurnHost,
    call: &ToolCall,
    round: u32,
) -> (ToolMessage, bool) {
    let questions = ask::normalize_questions(&call.args);
    if questions.is_empty() {
        let mut message = tool_message(call, ToolRunStatus::Error, round);
        message.result = Some(
            "ask_question needs a \"questions\" array; each item needs a \"question\" and an \"options\" array of {label, description}."
                .into(),
        );
        host.emit(AgentEvent::ToolAdded {
            session_id: session_id.to_string(),
            message: message.clone(),
        });
        return (message, false);
    }
    let mut message = tool_message(call, ToolRunStatus::Awaiting, round);
    host.emit(AgentEvent::ToolAdded {
        session_id: session_id.to_string(),
        message: message.clone(),
    });
    let started = Instant::now();
    let result = host.ask(session_id, &call.id, &questions);
    message.duration_ms = Some(started.elapsed().as_millis() as u64);
    message.status = ToolRunStatus::Done;
    message.result = Some(ask::format_answers(&questions, &result));
    message.data = serde_json::to_value(&result).ok();
    host.emit(AgentEvent::ToolUpdated {
        session_id: session_id.to_string(),
        message: message.clone(),
    });
    (message, host.stopped(session_id))
}

#[derive(Debug, Default)]
struct ToolOutput {
    output: String,
    is_error: bool,
    denied: bool,
    media: Vec<ToolMedia>,
    diff: Option<FileDiff>,
    data: Option<Value>,
}

fn execute_tool(
    call: &ToolCall,
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    mode: AgentMode,
    session_id: &str,
    host: &dyn TurnHost,
) -> Result<ToolOutput, String> {
    match call.name.as_str() {
        "todo_write" => {
            let items = todos::normalize_todos(&call.args);
            if items.is_empty() {
                return Ok(ToolOutput {
                    output: "todo_write needs a non-empty \"todos\" array of {content, status}."
                        .into(),
                    is_error: true,
                    ..ToolOutput::default()
                });
            }
            host.emit(AgentEvent::Todos {
                session_id: session_id.to_string(),
                items: items.clone(),
            });
            Ok(ToolOutput {
                output: todos::summary(&items),
                data: serde_json::to_value(&items).ok(),
                ..ToolOutput::default()
            })
        }
        "skill" => {
            let name = call.arg_str("name").unwrap_or_default().trim();
            if name.is_empty() {
                return Ok(ToolOutput {
                    output: "Missing string argument \"name\".".into(),
                    is_error: true,
                    ..ToolOutput::default()
                });
            }
            let file = call.arg_str("file");
            let value = daemon::read_skill(name, file).map_err(|error| error.message)?;
            let text = skill_text(&value);
            Ok(ToolOutput {
                output: shared::clip(&text, 60_000),
                ..ToolOutput::default()
            })
        }
        "subagent" => Ok(run_subagent(call, settings, model, mode)),
        name if name.starts_with("mcp__") => {
            let Some(rest) = name.strip_prefix("mcp__") else {
                unreachable!()
            };
            let Some((server, tool)) = rest.split_once("__") else {
                return Ok(ToolOutput {
                    output: format!("Malformed MCP tool name: {name}"),
                    is_error: true,
                    ..ToolOutput::default()
                });
            };
            let value =
                daemon::mcp_call(server, tool, &call.args).map_err(|error| error.message)?;
            let text = value
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| pretty(&value));
            Ok(ToolOutput {
                is_error: value
                    .get("isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                output: text,
                ..ToolOutput::default()
            })
        }
        name => {
            let payload = daemon::execute_tool(name, &call.args, mode.as_str(), None)
                .map_err(|error| error.message)?;
            let result = payload.get("result").cloned().unwrap_or(payload);
            Ok(format_result(name, &result))
        }
    }
}

fn skill_text(value: &Value) -> String {
    let name = value.get("name").and_then(Value::as_str).unwrap_or("skill");
    let file = value
        .get("file")
        .and_then(Value::as_str)
        .unwrap_or("SKILL.md");
    let directory = value.get("directory").and_then(Value::as_str).unwrap_or("");
    let content = value.get("content").and_then(Value::as_str).unwrap_or("");
    let mut parts = vec![
        format!("Skill: {name} · {file}"),
        format!("Directory: {directory}"),
        "────".to_string(),
        content.to_string(),
    ];
    if let Some(files) = value
        .get("files")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
    {
        parts.push("────".into());
        parts.push(format!(
            "Bundled files (read with this tool's \"file\" argument):\n{}",
            files
                .iter()
                .filter_map(Value::as_str)
                .map(|item| format!("- {item}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    parts.join("\n")
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn string_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn number_at(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn format_result(name: &str, result: &Value) -> ToolOutput {
    if let Some(text) = result.as_str() {
        return ToolOutput {
            output: text.to_string(),
            ..ToolOutput::default()
        };
    }
    let media: Vec<ToolMedia> = result
        .get("media")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value::<ToolMedia>(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    let diff: Option<FileDiff> = result
        .get("diff")
        .and_then(|value| serde_json::from_value(value.clone()).ok());

    let mut output = match name {
        "read_file" => {
            let path = string_at(result, "path").unwrap_or("file");
            if let Some(content) = string_at(result, "content") {
                format!("{path}\n{content}")
            } else if result
                .get("binary")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                let size = number_at(result, "size").unwrap_or(0.0) as u64;
                if let Some(limit) = number_at(result, "mediaLimit") {
                    format!(
                        "{path} is {size} bytes, larger than the {} byte limit for attached media.",
                        limit as u64
                    )
                } else {
                    format!(
                        "{path} is binary ({size} bytes); it is not an image, audio file or PDF."
                    )
                }
            } else {
                pretty(result)
            }
        }
        "list_files" => {
            let entries = result.get("entries").and_then(Value::as_array);
            let mut lines = Vec::new();
            if let Some(root) = string_at(result, "root").filter(|value| !value.is_empty()) {
                lines.push(format!("Root: {root}"));
            }
            for entry in entries.into_iter().flatten() {
                let path = string_at(entry, "path").unwrap_or("");
                match string_at(entry, "type").unwrap_or("file") {
                    "dir" => lines.push(format!("{path}/")),
                    "link" => lines.push(format!("{path} -> link")),
                    _ => {
                        if let Some(size) = number_at(entry, "size") {
                            lines.push(format!("{path}  ({} B)", size as u64));
                        } else {
                            lines.push(path.to_string());
                        }
                    }
                }
            }
            if lines.len() <= 1 && entries.map(|items| items.is_empty()).unwrap_or(true) {
                lines.push("This folder is empty.".into());
            }
            if result.get("truncated").and_then(Value::as_bool) == Some(true) {
                lines.push("… listing truncated. Narrow the path or reduce depth.".into());
            }
            lines.join("\n")
        }
        "grep" => {
            let matches = result.get("matches").and_then(Value::as_array);
            if matches.map(|items| items.is_empty()).unwrap_or(true) {
                format!(
                    "No matches for {}.",
                    string_at(result, "pattern").unwrap_or("the pattern")
                )
            } else {
                let mut lines: Vec<String> = matches
                    .into_iter()
                    .flatten()
                    .map(|entry| {
                        format!(
                            "{}:{}: {}",
                            string_at(entry, "file").unwrap_or(""),
                            number_at(entry, "line").unwrap_or(0.0) as u64,
                            string_at(entry, "text").unwrap_or("")
                        )
                    })
                    .collect();
                if result.get("truncated").and_then(Value::as_bool) == Some(true) {
                    lines.push("… results truncated.".into());
                }
                lines.join("\n")
            }
        }
        "shell" => {
            let mut parts = Vec::new();
            if let Some(stdout) = string_at(result, "stdout").filter(|value| !value.is_empty()) {
                parts.push(stdout.to_string());
            }
            if let Some(stderr) = string_at(result, "stderr").filter(|value| !value.is_empty()) {
                parts.push(format!("stderr:\n{stderr}"));
            }
            if let Some(code) = number_at(result, "code").filter(|code| *code != 0.0) {
                parts.push(format!("exit code: {}", code as i64));
            }
            if result.get("timedOut").and_then(Value::as_bool) == Some(true) {
                parts.push("The command timed out.".into());
            }
            if parts.is_empty() {
                "(no output)".into()
            } else {
                parts.join("\n")
            }
        }
        "git" => {
            let mut parts = Vec::new();
            if let Some(current) = string_at(result, "current").filter(|value| !value.is_empty()) {
                parts.push(format!("Current branch: {current}"));
            }
            if let Some(stdout) = string_at(result, "stdout").filter(|value| !value.is_empty()) {
                parts.push(stdout.to_string());
            }
            if let Some(stderr) = string_at(result, "stderr").filter(|value| !value.is_empty()) {
                parts.push(format!("stderr:\n{stderr}"));
            }
            if let Some(code) = number_at(result, "code").filter(|code| *code != 0.0) {
                parts.push(format!("exit code: {}", code as i64));
            }
            if parts.is_empty() {
                "Git completed with no output.".into()
            } else {
                parts.join("\n")
            }
        }
        "web_search" => {
            let results = result.get("results").and_then(Value::as_array);
            if results.map(|items| items.is_empty()).unwrap_or(true) {
                "No results found.".into()
            } else {
                results
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(index, item)| {
                        let mut line =
                            format!("{}. {}", index + 1, string_at(item, "title").unwrap_or(""));
                        if let Some(url) = string_at(item, "url") {
                            line.push_str(&format!("\n   {url}"));
                        }
                        if let Some(snippet) =
                            string_at(item, "snippet").filter(|value| !value.is_empty())
                        {
                            line.push_str(&format!("\n   {snippet}"));
                        }
                        line
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n")
            }
        }
        "read_url" => string_at(result, "content")
            .map(str::to_string)
            .unwrap_or_else(|| pretty(result)),
        "write_file" | "rewrite_file" => {
            let path = string_at(result, "path").unwrap_or("file");
            if let Some(bytes) = number_at(result, "bytes") {
                format!("Wrote {path} ({} bytes).", bytes as u64)
            } else {
                format!("Wrote {path}.")
            }
        }
        "edit_file" => {
            let path = string_at(result, "path").unwrap_or("file");
            let replacements = number_at(result, "replacements").unwrap_or(1.0) as u64;
            format!(
                "Edited {path} · {replacements} replacement{}.",
                if replacements == 1 { "" } else { "s" }
            )
        }
        _ => {
            if let Some(output) = string_at(result, "output") {
                output.to_string()
            } else {
                pretty(result)
            }
        }
    };

    if !media.is_empty() && output.trim().is_empty() {
        output = format!("{} media file(s) attached.", media.len());
    }
    if let Some(limit) = number_at(result, "mediaLimit") {
        if result.get("media").is_none()
            && result.get("binary").and_then(Value::as_bool) == Some(true)
        {
            output = format!("{output}\nMedia limit: {} bytes.", limit as u64);
        }
    }

    ToolOutput {
        is_error: result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        output,
        media,
        diff,
        data: Some(result.clone()),
        denied: false,
    }
}

// ---------------------------------------------------------------------------
// Subagents
// ---------------------------------------------------------------------------

fn subagent_tools(kind: &str, settings: &AppSettings, mode: AgentMode) -> Vec<ToolSchema> {
    let mut out: Vec<ToolSchema> = shared::builtin_tools()
        .into_iter()
        .filter(|tool| {
            shared::read_only_tool(&tool.name)
                && tool.name != "ask_question"
                && tool.name != "todo_write"
        })
        .filter(|tool| settings.tool_enabled(&tool.name))
        .collect();
    out.push(
        shared::builtin_tools()
            .into_iter()
            .find(|tool| tool.name == "shell")
            .expect("shell schema"),
    );
    if kind == "research" {
        for name in ["web_search", "read_url"] {
            if let Some(tool) = shared::builtin_tools()
                .into_iter()
                .find(|tool| tool.name == name)
            {
                out.push(tool);
            }
        }
    }
    if mode.is_plan() {
        out.retain(|tool| shared::read_only_tool(&tool.name) || tool.name == "shell");
    }
    out
}

fn run_subagent(
    call: &ToolCall,
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    _mode: AgentMode,
) -> ToolOutput {
    let task = call.arg_str("task").unwrap_or("").trim();
    let context = call.arg_str("context").unwrap_or("").trim();
    let kind = call.arg_str("type").unwrap_or("explore");
    if task.is_empty() {
        return ToolOutput {
            output: "Missing string argument \"task\".".into(),
            is_error: true,
            ..ToolOutput::default()
        };
    }
    let tools = subagent_tools(kind, settings, AgentMode::Plan);
    let system = format!(
        "{}\n\nYou cannot edit files, run mutating shell commands or change git state.",
        prompt::subagent_prompt(kind)
    );
    let first = format!(
        "Task: {task}{}",
        if context.is_empty() {
            String::new()
        } else {
            format!("\n\nContext:\n{context}")
        }
    );
    let mut history: Vec<Message> = vec![Message::user(first, now_ms())];
    let mut rounds = 0u32;
    let mut tool_calls = 0u32;
    let mut capped = false;
    let mut report = String::new();
    let mut last_error: Option<String> = None;

    while rounds < 6 {
        rounds += 1;
        let mut text = String::new();
        let mut reasoning = String::new();
        let mut on_text = |delta: &str| text.push_str(delta);
        let mut on_reasoning = |delta: &str| reasoning.push_str(delta);
        let mut on_usage = |_usage: &Usage| {};
        let mut on_tool_calls = |_calls: &[ToolCall]| {};
        let stop = AtomicBool::new(false);
        let request = shared::AdapterRequest {
            settings,
            model,
            history: &history,
            system: &system,
            tools: &tools,
            stop: &stop,
            on_text: &mut on_text,
            on_reasoning: &mut on_reasoning,
            on_usage: &mut on_usage,
            on_tool_calls: &mut on_tool_calls,
        };
        let kind_api =
            providers::api_kind_for(&settings.provider, &active_model_id(settings), model);
        let result = match kind_api.as_str() {
            "anthropic" => anthropic::stream(request),
            "gemini" => gemini::stream(request),
            "openai-responses" => openai_responses::stream(request),
            _ => openai::stream(request),
        };
        match result {
            Ok(value) => {
                report = value.content.clone();
                let assistant = AssistantMessage {
                    id: new_id("msg"),
                    content: value.content,
                    reasoning: value.reasoning,
                    thinking_blocks: if value.thinking_blocks.is_empty() {
                        None
                    } else {
                        Some(value.thinking_blocks)
                    },
                    tool_calls: value.tool_calls.clone(),
                    round: rounds,
                    created_at: now_ms(),
                    ..AssistantMessage::default()
                };
                history.push(Message::Assistant {
                    data: assistant.clone(),
                });
                if assistant.tool_calls.is_empty() {
                    break;
                }
                for child_call in &assistant.tool_calls {
                    if child_call.name == "ask_question" || child_call.name == "todo_write" {
                        continue;
                    }
                    tool_calls += 1;
                    let output = daemon::execute_tool(
                        &child_call.name,
                        &child_call.args,
                        AgentMode::Plan.as_str(),
                        None,
                    )
                    .map(|payload| {
                        let result = payload.get("result").cloned().unwrap_or(payload);
                        format_result(&child_call.name, &result).output
                    })
                    .unwrap_or_else(|error| format!("Tool error: {}", error.message));
                    let tool = ToolMessage {
                        id: new_id("tool"),
                        call: child_call.clone(),
                        status: ToolRunStatus::Done,
                        result: Some(shared::clip(&output, 12_000)),
                        round: rounds,
                        created_at: now_ms(),
                        ..ToolMessage::default()
                    };
                    history.push(Message::Tool { data: tool });
                }
            }
            Err(problem) => {
                last_error = Some(problem);
                break;
            }
        }
    }

    if rounds >= 6 {
        capped = true;
        history.push(Message::user(
            "Stop investigating now. Return your final report with concrete findings and file paths.",
            now_ms(),
        ));
        let mut text = String::new();
        let mut on_text = |delta: &str| text.push_str(delta);
        let mut on_reasoning = |_delta: &str| {};
        let mut on_usage = |_usage: &Usage| {};
        let mut on_tool_calls = |_calls: &[ToolCall]| {};
        let stop = AtomicBool::new(false);
        let request = shared::AdapterRequest {
            settings,
            model,
            history: &history,
            system: &system,
            tools: &[],
            stop: &stop,
            on_text: &mut on_text,
            on_reasoning: &mut on_reasoning,
            on_usage: &mut on_usage,
            on_tool_calls: &mut on_tool_calls,
        };
        let kind_api =
            providers::api_kind_for(&settings.provider, &active_model_id(settings), model);
        let result = match kind_api.as_str() {
            "anthropic" => anthropic::stream(request),
            "gemini" => gemini::stream(request),
            "openai-responses" => openai_responses::stream(request),
            _ => openai::stream(request),
        };
        if let Ok(value) = result {
            report = value.content;
        }
    }

    if report.trim().is_empty() {
        if let Some(error) = last_error {
            return ToolOutput {
                output: format!("Subagent failed: {error}"),
                is_error: true,
                ..ToolOutput::default()
            };
        }
        report = "The subagent finished without a report.".into();
    }
    let footer = format!(
        "\n\n— subagent: {tool_calls} tool call{}, {rounds} round{}{}",
        if tool_calls == 1 { "" } else { "s" },
        if rounds == 1 { "" } else { "s" },
        if capped {
            ", stopped at its round budget"
        } else {
            ""
        }
    );
    ToolOutput {
        output: shared::clip(&report, MAX_TOOL_OUTPUT) + &footer,
        ..ToolOutput::default()
    }
}

// ---------------------------------------------------------------------------
// Plain completions: titles and compaction
// ---------------------------------------------------------------------------

/// One tool-free completion.  Used by the title and compaction services.
pub fn complete(
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    system: &str,
    prompt: &str,
) -> Result<String, String> {
    let stop = AtomicBool::new(false);
    let history = vec![Message::user(prompt.to_string(), now_ms())];
    let mut text = String::new();
    let mut reasoning = String::new();
    let mut on_text = |delta: &str| text.push_str(delta);
    let mut on_reasoning = |delta: &str| reasoning.push_str(delta);
    let mut on_usage = |_usage: &Usage| {};
    let mut on_tool_calls = |_calls: &[ToolCall]| {};
    let request = shared::AdapterRequest {
        settings,
        model,
        history: &history,
        system,
        tools: &[],
        stop: &stop,
        on_text: &mut on_text,
        on_reasoning: &mut on_reasoning,
        on_usage: &mut on_usage,
        on_tool_calls: &mut on_tool_calls,
    };
    let kind = providers::api_kind_for(&settings.provider, &active_model_id(settings), model);
    let result = match kind.as_str() {
        "anthropic" => anthropic::stream(request),
        "gemini" => gemini::stream(request),
        "openai-responses" => openai_responses::stream(request),
        _ => openai::stream(request),
    }?;
    Ok(result.content)
}

pub fn generate_title(
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    first_user: &str,
    first_answer: &str,
) -> Result<String, String> {
    let (system, prompt) = prompt::title_prompt(first_user, first_answer);
    let title = complete(settings, model, &system, &prompt)?;
    let title = title
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_string();
    if title.is_empty() {
        return Err("empty title".into());
    }
    Ok(title.chars().take(80).collect())
}

/// Compact a transcript into a Markdown handoff summary.
pub fn compact_transcript(
    settings: &AppSettings,
    model: Option<&ModelInfo>,
    transcript: &str,
    previous: &str,
    focus: &str,
) -> Result<String, String> {
    let (system, prompt) = prompt::compaction_prompt(transcript, previous, focus);
    let summary = complete(settings, model, &system, &prompt)?;
    if summary.trim().is_empty() {
        return Err("The model returned an empty summary.".into());
    }
    Ok(summary.trim().to_string())
}

pub fn transcript(history: &[Message]) -> String {
    let mut out = String::new();
    for turn in conversation::group_conversation_turns(history) {
        if let Some(user) = &turn.user {
            out.push_str(&format!("## User\n{}\n\n", user.content));
        }
        for assistant in turn.assistants() {
            if !assistant.content.trim().is_empty() {
                out.push_str(&format!("## Assistant\n{}\n\n", assistant.content));
            }
            for call in &assistant.tool_calls {
                out.push_str(&format!(
                    "Tool call `{}` with {}\n",
                    call.name,
                    shared::clip(&call.args.to_string(), 600)
                ));
            }
        }
        for tool in turn.tools() {
            out.push_str(&format!(
                "Tool `{}` ({}): {}\n\n",
                tool.call.name,
                tool.status_string(),
                shared::clip(tool.result.as_deref().unwrap_or(""), 1200)
            ));
        }
    }
    shared::clip(&out, 60_000)
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

pub fn active_model_id(settings: &AppSettings) -> String {
    settings.model.trim().to_string()
}

pub fn message_cost(usage: Option<&Usage>, model: Option<&ModelInfo>) -> Option<f64> {
    let usage = usage?;
    if let Some(cost) = usage.cost.filter(|cost| cost.is_finite() && *cost > 0.0) {
        return Some(cost);
    }
    let pricing = model?.pricing.as_ref()?;
    let input = usage.input.unwrap_or(0) as f64;
    let output = usage.output.unwrap_or(0) as f64;
    let cost = (input * pricing.input + output * pricing.output) / 1_000_000.0;
    if cost > 0.0 {
        Some(cost)
    } else {
        None
    }
}

impl ToolMessage {
    fn status_string(&self) -> &'static str {
        match self.status {
            ToolRunStatus::Running => "running",
            ToolRunStatus::Done => "done",
            ToolRunStatus::Error => "error",
            ToolRunStatus::Denied => "denied",
            ToolRunStatus::Awaiting => "awaiting",
        }
    }
}

#[allow(dead_code)]
fn _daemon_error_is_send(_: DaemonError) {}

#[allow(dead_code)]
fn _thinking_is_send(_: ThinkingBlock) {}

#[allow(dead_code)]
fn _keep_round_field_used(message: &AssistantMessage) -> u32 {
    message.round
}
