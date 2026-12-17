//! HTTP client for the local CreateCode daemon.
//!
//! The desktop client never talks to a provider directly: the daemon owns
//! credentials, the workspace, tools, MCP, extensions and deploys. This module
//! mirrors `src/lib/daemon.ts`: one session cookie plus a CSRF header, a single
//! retry after a daemon restart, typed snapshot helpers and the three streaming
//! endpoints (`/api/llm`, `/api/terminal/run`, `/api/deploy`).

use crate::model::types::{
    ChatSession, DaemonSnapshot, DeployDetection, ExtensionInfo, ExtensionListing, GitSummary,
    InstalledSkill, McpServer, ModelInfo, ProviderStatus, WorkspaceFile, WorkspaceInfo,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

pub const DEFAULT_BASE: &str = "http://127.0.0.1:4174";

/// A cooperative stop signal.  `AtomicBool` implements it, and the agent loop
/// uses its own implementation so a stop can also abort blocked approvals.
pub trait StopSignal: Send + Sync {
    fn stopped(&self) -> bool;
}

impl StopSignal for AtomicBool {
    fn stopped(&self) -> bool {
        self.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone)]
pub struct DaemonError {
    pub message: String,
    pub status: u16,
    pub code: String,
}

impl DaemonError {
    pub fn new(message: impl Into<String>, status: u16, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status,
            code: code.into(),
        }
    }

    pub fn aborted() -> Self {
        Self::new("Stopped.", 0, "aborted")
    }

    pub fn is_aborted(&self) -> bool {
        self.code == "aborted"
    }
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DaemonError {}

pub type Result<T> = std::result::Result<T, DaemonError>;

fn base() -> String {
    for key in ["CREATECODE_DAEMON_URL", "CREATECODE_DAEMON"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return value.trim_end_matches('/').to_string();
            }
        }
    }
    DEFAULT_BASE.to_string()
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(timeout)
        .timeout_write(Duration::from_secs(30))
        .user_agent(concat!("CreateCode-Iced/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn normal_agent() -> ureq::Agent {
    agent(Duration::from_secs(45))
}

fn stream_agent() -> ureq::Agent {
    agent(Duration::from_secs(600))
}

#[derive(Debug, Default, Clone)]
struct Session {
    csrf: String,
    cookie: String,
}

static SESSION: Mutex<Session> = Mutex::new(Session {
    csrf: String::new(),
    cookie: String::new(),
});

pub fn ensure_session(force: bool) -> Result<()> {
    let mut session = SESSION.lock().unwrap_or_else(|poison| poison.into_inner());
    if !force && !session.csrf.is_empty() {
        return Ok(());
    }
    let url = format!("{}/api/session", base());
    let result = normal_agent()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string("{}");
    match result {
        Ok(response) => {
            let cookie = response
                .all("set-cookie")
                .into_iter()
                .filter_map(|value| value.split(';').next())
                .filter(|value| value.contains('='))
                .collect::<Vec<_>>()
                .join("; ");
            let body = response.into_string().unwrap_or_else(|_| "{}".into());
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let csrf = parsed
                .get("csrf")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            *session = Session { csrf, cookie };
            Ok(())
        }
        Err(error) => {
            session.csrf.clear();
            session.cookie.clear();
            Err(map_transport(error, "CreateCode's local daemon is not reachable. Start it with `npm start` in the CreateCode folder, then reopen the app."))
        }
    }
}

fn map_transport(error: ureq::Error, unreachable: &str) -> DaemonError {
    match error {
        ureq::Error::Status(status, response) => {
            parse_error(status, &response.into_string().unwrap_or_default())
        }
        ureq::Error::Transport(_) => DaemonError::new(unreachable, 0, "daemon_unreachable"),
    }
}

fn parse_error(status: u16, raw: &str) -> DaemonError {
    if let Ok(value) = serde_json::from_str::<Value>(raw) {
        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("The local daemon returned an error.");
            let code = error
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("daemon_error");
            let status = error
                .get("status")
                .and_then(Value::as_u64)
                .unwrap_or(status as u64) as u16;
            return DaemonError::new(message, status, code);
        }
    }
    let text = raw.trim();
    DaemonError::new(
        if text.is_empty() {
            format!("The local daemon returned {status}.")
        } else {
            text.chars().take(400).collect::<String>()
        },
        status,
        "daemon_error",
    )
}

fn with_auth(request: ureq::Request, session: &Session, method: &str) -> ureq::Request {
    let mut request = request.set("Accept", "application/json");
    if !session.cookie.is_empty() {
        request = request.set("Cookie", &session.cookie);
    }
    if method != "GET" && method != "HEAD" && !session.csrf.is_empty() {
        request = request.set("x-createcode-csrf", &session.csrf);
    }
    request
}

pub fn request(method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
    request_retry(method, path, body, true)
}

fn request_retry(method: &str, path: &str, body: Option<&Value>, retry: bool) -> Result<Value> {
    ensure_session(false)?;
    let session = SESSION
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    let url = format!("{}{}", base(), path);
    let request = with_auth(normal_agent().request(method, &url), &session, method);
    let result = match body {
        Some(value) => request
            .set("Content-Type", "application/json")
            .send_string(&value.to_string()),
        None => request.call(),
    };
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(401, _)) if retry => {
            ensure_session(true)?;
            return request_retry(method, path, body, false);
        }
        Err(ureq::Error::Status(status, response)) => {
            return Err(parse_error(
                status,
                &response.into_string().unwrap_or_default(),
            ));
        }
        Err(ureq::Error::Transport(_)) => {
            return Err(DaemonError::new(
                "Lost the connection to the local daemon. Check that it is still running.",
                0,
                "daemon_unreachable",
            ));
        }
    };
    let status = response.status();
    if !(200..300).contains(&status) {
        return Err(parse_error(
            status,
            &response.into_string().unwrap_or_default(),
        ));
    }
    if status == 204 {
        return Ok(Value::Null);
    }
    let text = response.into_string().unwrap_or_default();
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|error| {
        DaemonError::new(
            format!("The daemon returned invalid JSON: {error}"),
            status,
            "invalid_json",
        )
    })
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Boot and settings
// ---------------------------------------------------------------------------

pub fn health() -> Result<Value> {
    request("GET", "/api/health", None)
}

pub fn state() -> Result<DaemonSnapshot> {
    let value = request("GET", "/api/state", None)?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The daemon snapshot could not be read: {error}"),
            0,
            "bad_snapshot",
        )
    })
}

pub fn patch_settings(patch: &Value) -> Result<AppSettingsResponse> {
    let value = request("PATCH", "/api/settings", Some(patch))?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("Settings could not be read: {error}"),
            0,
            "bad_settings",
        )
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsResponse {
    #[serde(default)]
    pub settings: crate::model::types::AppSettings,
}

pub fn save_chats(sessions: &[ChatSession], active_id: Option<&str>) -> Result<Value> {
    request(
        "PUT",
        "/api/chats",
        Some(&json!({ "sessions": sessions, "activeId": active_id })),
    )
}

pub fn migrate(payload: Value) -> Result<Value> {
    request("POST", "/api/migrate", Some(&payload))
}

pub fn reset(scope: &str) -> Result<DaemonSnapshot> {
    let value = request("POST", "/api/reset", Some(&json!({ "scope": scope })))?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("Reset response could not be read: {error}"),
            0,
            "bad_snapshot",
        )
    })
}

// ---------------------------------------------------------------------------
// Providers and models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct ProvidersResponse {
    #[serde(default)]
    pub providers: Vec<ProviderStatus>,
}

pub fn providers() -> Result<Vec<ProviderStatus>> {
    let value = request("GET", "/api/providers", None)?;
    Ok(serde_json::from_value::<ProvidersResponse>(value)
        .map(|response| response.providers)
        .unwrap_or_default())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsResponse {
    #[serde(default)]
    pub models: Vec<ModelInfo>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub catalog_error: String,
}

pub fn models(provider_id: &str) -> Result<ModelsResponse> {
    let value = request(
        "GET",
        &format!("/api/models?provider={}", encode(provider_id)),
        None,
    )?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The model list could not be read: {error}"),
            0,
            "bad_models",
        )
    })
}

pub fn set_provider_key(provider_id: &str, api_key: &str) -> Result<Value> {
    let path = format!("/api/providers/{}/key", encode(provider_id));
    if api_key.trim().is_empty() {
        request("DELETE", &path, None)
    } else {
        request("PUT", &path, Some(&json!({ "apiKey": api_key })))
    }
}

pub fn set_search_key(api_key: &str) -> Result<Value> {
    request(
        "PUT",
        "/api/search/key",
        Some(&json!({ "apiKey": api_key })),
    )
}

pub fn set_deploy_credentials(provider_id: &str, fields: &Value) -> Result<Value> {
    request(
        "PUT",
        &format!("/api/deploy/credentials/{}", encode(provider_id)),
        Some(fields),
    )
}

// ---------------------------------------------------------------------------
// Workspace and git
// ---------------------------------------------------------------------------

pub fn add_workspace(path: &str) -> Result<Value> {
    request("POST", "/api/workspaces", Some(&json!({ "path": path })))
}

pub fn forget_workspace() -> Result<WorkspaceInfo> {
    let value = request("DELETE", "/api/workspaces", None)?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("Workspace response could not be read: {error}"),
            0,
            "bad_workspace",
        )
    })
}

pub fn remove_workspace(path: &str) -> Result<WorkspaceInfo> {
    let value = request(
        "DELETE",
        &format!("/api/workspaces?path={}", encode(path)),
        None,
    )?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("Workspace response could not be read: {error}"),
            0,
            "bad_workspace",
        )
    })
}

pub fn browse(path: &str) -> Result<Value> {
    request(
        "GET",
        &format!("/api/workspaces/browse?path={}", encode(path)),
        None,
    )
}

pub fn workspace_tree(path: &str, depth: u32) -> Result<Value> {
    request(
        "GET",
        &format!("/api/workspace/tree?depth={depth}&path={}", encode(path)),
        None,
    )
}

pub fn read_workspace_file(path: &str) -> Result<WorkspaceFile> {
    let value = request(
        "GET",
        &format!("/api/workspace/file?path={}", encode(path)),
        None,
    )?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The file could not be read: {error}"),
            0,
            "bad_file",
        )
    })
}

pub fn write_workspace_file(path: &str, content: &str) -> Result<Value> {
    request(
        "PUT",
        "/api/workspace/file",
        Some(&json!({ "path": path, "content": content })),
    )
}

pub fn create_workspace_entry(path: &str, kind: &str) -> Result<Value> {
    request(
        "POST",
        "/api/workspace/file",
        Some(&json!({ "action": "create", "path": path, "type": kind })),
    )
}

pub fn rename_workspace_entry(from: &str, to: &str) -> Result<Value> {
    request(
        "POST",
        "/api/workspace/file",
        Some(&json!({ "action": "rename", "from": from, "to": to })),
    )
}

pub fn delete_workspace_entry(path: &str) -> Result<Value> {
    request(
        "POST",
        "/api/workspace/file",
        Some(&json!({ "action": "delete", "path": path })),
    )
}

pub fn project_instructions() -> Result<Value> {
    request("GET", "/api/workspace/instructions", None)
}

pub fn git_summary() -> Result<GitSummary> {
    let value = request("GET", "/api/git", None)?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("Git state could not be read: {error}"),
            0,
            "bad_git",
        )
    })
}

pub fn run_git(action: &str, args: &Value, mode: &str) -> Result<Value> {
    request(
        "POST",
        "/api/git",
        Some(&json!({ "action": action, "args": args, "mode": mode })),
    )
}

pub fn preview_token() -> Result<String> {
    let value = request("GET", "/api/preview/token", None)?;
    Ok(value
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

pub fn checkpoint(id: &str) -> Result<Value> {
    request("GET", &format!("/api/checkpoints/{}", encode(id)), None)
}

pub fn restore_checkpoint(id: &str) -> Result<Value> {
    request(
        "POST",
        &format!("/api/checkpoints/{}/restore", encode(id)),
        Some(&json!({})),
    )
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

pub fn execute_tool(
    name: &str,
    args: &Value,
    mode: &str,
    checkpoint: Option<&str>,
) -> Result<Value> {
    request(
        "POST",
        "/api/tools/execute",
        Some(&json!({
            "name": name,
            "args": args,
            "mode": mode,
            "checkpoint": checkpoint,
        })),
    )
}

// ---------------------------------------------------------------------------
// MCP, skills and extensions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct McpList {
    #[serde(default)]
    pub servers: Vec<McpServer>,
}

pub fn mcp_list() -> Result<Vec<McpServer>> {
    let value = request("GET", "/api/mcp", None)?;
    Ok(serde_json::from_value::<McpList>(value)
        .map(|list| list.servers)
        .unwrap_or_default())
}

pub fn mcp_save(servers: &Value) -> Result<Vec<McpServer>> {
    let value = request("PUT", "/api/mcp", Some(&json!({ "servers": servers })))?;
    Ok(serde_json::from_value::<McpList>(value)
        .map(|list| list.servers)
        .unwrap_or_default())
}

pub fn mcp_action(id: &str, action: &str) -> Result<Vec<McpServer>> {
    let value = request(
        "POST",
        &format!("/api/mcp/{}/{}", encode(id), encode(action)),
        Some(&json!({})),
    )?;
    Ok(serde_json::from_value::<McpList>(value)
        .map(|list| list.servers)
        .unwrap_or_default())
}

pub fn mcp_authorize(id: &str) -> Result<String> {
    let value = request(
        "POST",
        &format!("/api/mcp/{}/authorize", encode(id)),
        Some(&json!({})),
    )?;
    Ok(value
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

pub fn mcp_logout(id: &str) -> Result<Vec<McpServer>> {
    let value = request(
        "POST",
        &format!("/api/mcp/{}/logout", encode(id)),
        Some(&json!({})),
    )?;
    Ok(serde_json::from_value::<McpList>(value)
        .map(|list| list.servers)
        .unwrap_or_default())
}

pub fn mcp_call(server: &str, tool: &str, args: &Value) -> Result<Value> {
    request(
        "POST",
        "/api/mcp/call",
        Some(&json!({ "server": server, "tool": tool, "args": args })),
    )
}

#[derive(Debug, Clone, Deserialize)]
pub struct SkillsList {
    #[serde(default)]
    pub skills: Vec<InstalledSkill>,
}

pub fn skills() -> Result<Vec<InstalledSkill>> {
    let value = request("GET", "/api/skills", None)?;
    Ok(serde_json::from_value::<SkillsList>(value)
        .map(|list| list.skills)
        .unwrap_or_default())
}

pub fn set_skill_enabled(name: &str, enabled: bool) -> Result<Vec<InstalledSkill>> {
    let value = request(
        "PUT",
        &format!("/api/skills/{}/enabled", encode(name)),
        Some(&json!({ "enabled": enabled })),
    )?;
    Ok(value
        .get("skills")
        .cloned()
        .and_then(|skills| serde_json::from_value::<Vec<InstalledSkill>>(skills).ok())
        .unwrap_or_default())
}

pub fn remove_skill(name: &str) -> Result<Vec<InstalledSkill>> {
    let value = request("DELETE", &format!("/api/skills/{}", encode(name)), None)?;
    Ok(value
        .get("skills")
        .cloned()
        .and_then(|skills| serde_json::from_value::<Vec<InstalledSkill>>(skills).ok())
        .unwrap_or_default())
}

pub fn read_skill(name: &str, file: Option<&str>) -> Result<Value> {
    request(
        "POST",
        "/api/skills/read",
        Some(&json!({ "name": name, "file": file })),
    )
}

pub fn extensions() -> Result<ExtensionListing> {
    let value = request("GET", "/api/extensions", None)?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The extension list could not be read: {error}"),
            0,
            "bad_extensions",
        )
    })
}

pub fn set_extension_enabled(id: &str, enabled: bool) -> Result<ExtensionInfo> {
    let value = request(
        "PUT",
        &format!("/api/extensions/{}/enabled", encode(id)),
        Some(&json!({ "enabled": enabled })),
    )?;
    parse_extension(value)
}

pub fn set_extension_trust(id: &str, trust: &str, confirm: Option<&str>) -> Result<ExtensionInfo> {
    let value = request(
        "PUT",
        &format!("/api/extensions/{}/trust", encode(id)),
        Some(&json!({ "trust": trust, "confirm": confirm })),
    )?;
    parse_extension(value)
}

pub fn remove_extension(id: &str, remove_data: bool) -> Result<Value> {
    let suffix = if remove_data { "?data=1" } else { "" };
    request(
        "DELETE",
        &format!("/api/extensions/{}{suffix}", encode(id)),
        None,
    )
}

pub fn reload_extensions(id: Option<&str>) -> Result<ExtensionListing> {
    let path = match id {
        Some(id) => format!("/api/extensions/{}/reload", encode(id)),
        None => "/api/extensions/reload".into(),
    };
    let value = request("POST", &path, Some(&json!({})))?;
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The extension list could not be read: {error}"),
            0,
            "bad_extensions",
        )
    })
}

pub fn restart_daemon() -> Result<Value> {
    request("POST", "/api/extensions/restart", Some(&json!({})))
}

fn parse_extension(value: Value) -> Result<ExtensionInfo> {
    if let Some(extension) = value.get("extension") {
        return serde_json::from_value(extension.clone()).map_err(|error| {
            DaemonError::new(
                format!("The extension could not be read: {error}"),
                0,
                "bad_extension",
            )
        });
    }
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The extension could not be read: {error}"),
            0,
            "bad_extension",
        )
    })
}

// ---------------------------------------------------------------------------
// Deploy
// ---------------------------------------------------------------------------

pub fn detect_deploy(path: &str) -> Result<DeployDetection> {
    let value = request("POST", "/api/deploy/detect", Some(&json!({ "path": path })))?;
    if let Some(project) = value.get("project") {
        return serde_json::from_value(project.clone()).map_err(|error| {
            DaemonError::new(
                format!("The project could not be read: {error}"),
                0,
                "bad_deploy",
            )
        });
    }
    serde_json::from_value(value).map_err(|error| {
        DaemonError::new(
            format!("The project could not be read: {error}"),
            0,
            "bad_deploy",
        )
    })
}

/// A raw NDJSON deployment event.
#[derive(Debug, Clone)]
pub enum DeployEvent {
    Start { provider: String, path: String },
    Step { id: String, label: String },
    Log { stream: String, text: String },
    Done { provider: String, url: String },
    Error { message: String },
    Raw(Value),
}

impl DeployEvent {
    fn from_value(value: Value) -> Self {
        match value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "start" => DeployEvent::Start {
                provider: value
                    .get("provider")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
                path: value
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            },
            "step" => DeployEvent::Step {
                id: value
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
                label: value
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            },
            "log" => DeployEvent::Log {
                stream: value
                    .get("stream")
                    .and_then(Value::as_str)
                    .unwrap_or("meta")
                    .into(),
                text: value
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            },
            "done" => DeployEvent::Done {
                provider: value
                    .get("result")
                    .and_then(|result| result.get("provider"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
                url: value
                    .get("result")
                    .and_then(|result| result.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            },
            "error" => DeployEvent::Error {
                message: value
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            },
            _ => DeployEvent::Raw(value),
        }
    }
}

#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Out(String),
    Exit {
        code: i32,
        cwd: String,
        killed: bool,
    },
    Error(String),
}

// ---------------------------------------------------------------------------
// Streaming
// ---------------------------------------------------------------------------

fn open_stream(
    method: &str,
    path: &str,
    body: Option<&Value>,
    retry: bool,
) -> Result<Box<dyn Read + Send + Sync>> {
    ensure_session(false)?;
    let session = SESSION
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    let url = format!("{}{}", base(), path);
    let request = with_auth(stream_agent().request(method, &url), &session, method);
    let result = match body {
        Some(value) => request
            .set("Content-Type", "application/json")
            .send_string(&value.to_string()),
        None => request.call(),
    };
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(401, _)) if retry => {
            ensure_session(true)?;
            return open_stream(method, path, body, false);
        }
        Err(ureq::Error::Status(status, response)) => {
            return Err(parse_error(
                status,
                &response.into_string().unwrap_or_default(),
            ));
        }
        Err(ureq::Error::Transport(_)) => {
            return Err(DaemonError::new(
                "Lost the connection to the local daemon while streaming.",
                0,
                "daemon_unreachable",
            ));
        }
    };
    Ok(Box::new(response.into_reader()))
}

/// POST `/api/llm` and hand every SSE `data:` payload to the adapter parser.
/// Returns early (with an aborted error) as soon as `stop` flips.
pub fn stream_llm(
    provider: &str,
    kind: &str,
    model: &str,
    body: &Value,
    stop: &dyn StopSignal,
    on_data: &mut dyn FnMut(&str),
) -> Result<()> {
    let payload = json!({
        "provider": provider,
        "kind": kind,
        "model": model,
        "body": body,
    });
    let reader = open_stream("POST", "/api/llm", Some(&payload), true)?;
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    let mut data = String::new();
    loop {
        if stop.stopped() {
            return Err(DaemonError::aborted());
        }
        line.clear();
        let read = reader.read_line(&mut line).map_err(|error| {
            DaemonError::new(
                format!("The model stream stopped: {error}"),
                0,
                "stream_error",
            )
        })?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if !data.is_empty() {
                on_data(data.trim_end());
                data.clear();
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.trim_start());
        }
    }
    if !data.trim().is_empty() {
        on_data(data.trim());
    }
    Ok(())
}

pub fn stream_terminal(
    command: &str,
    cwd: &str,
    stop: &dyn StopSignal,
    on_event: &mut dyn FnMut(TerminalEvent),
) -> Result<()> {
    let payload = json!({ "command": command, "cwd": cwd });
    let reader = open_stream("POST", "/api/terminal/run", Some(&payload), true)?;
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        if stop.stopped() {
            return Ok(());
        }
        line.clear();
        let read = reader.read_line(&mut line).map_err(|error| {
            DaemonError::new(
                format!("The terminal stream stopped: {error}"),
                0,
                "stream_error",
            )
        })?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(value) => match value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
            {
                "out" => on_event(TerminalEvent::Out(
                    value
                        .get("data")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                )),
                "exit" => on_event(TerminalEvent::Exit {
                    code: value.get("code").and_then(Value::as_i64).unwrap_or(0) as i32,
                    cwd: value
                        .get("cwd")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                    killed: value
                        .get("killed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                }),
                "error" => on_event(TerminalEvent::Error(
                    value
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                )),
                _ => {}
            },
            Err(_) => on_event(TerminalEvent::Out(format!("{trimmed}\n"))),
        }
    }
    Ok(())
}

pub fn stream_deploy(
    request_body: &Value,
    stop: &dyn StopSignal,
    on_event: &mut dyn FnMut(DeployEvent),
) -> Result<()> {
    let reader = open_stream("POST", "/api/deploy", Some(request_body), true)?;
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        if stop.stopped() {
            return Ok(());
        }
        line.clear();
        let read = reader.read_line(&mut line).map_err(|error| {
            DaemonError::new(
                format!("The deploy stream stopped: {error}"),
                0,
                "stream_error",
            )
        })?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(value) => on_event(DeployEvent::from_value(value)),
            Err(_) => on_event(DeployEvent::Log {
                stream: "meta".into(),
                text: trimmed.to_string(),
            }),
        }
    }
    Ok(())
}
