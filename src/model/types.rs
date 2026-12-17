//! Domain types.  They mirror `src/types.ts` and the daemon wire format
//! (camelCase) so snapshots, chats and settings round-trip without a mapping
//! layer.  Unknown fields are ignored and every collection has a default,
//! which is what makes snapshot hydration resilient across app versions.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

pub const APP_VERSION: &str = "4.1.0";
pub const APP_NAME: &str = "CreateCode";
pub const APP_ID: &str = "dev.bibobonking.createcode";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AgentMode {
    #[default]
    Build,
    Plan,
}

impl AgentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Plan => "plan",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Build => "Build",
            Self::Plan => "Plan",
        }
    }

    pub fn is_plan(self) -> bool {
        matches!(self, Self::Plan)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ToolRunStatus {
    #[default]
    Running,
    Done,
    Error,
    Denied,
    Awaiting,
}

impl ToolRunStatus {
    pub fn is_settled(self) -> bool {
        matches!(self, Self::Done | Self::Error | Self::Denied)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    #[default]
    Text,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: AttachmentKind,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub data_url: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default)]
    pub thought_signature: Option<String>,
}

impl ToolCall {
    pub fn arg(&self, key: &str) -> Option<&Value> {
        self.args.get(key)
    }

    pub fn arg_str(&self, key: &str) -> Option<&str> {
        self.args.get(key).and_then(Value::as_str)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UserMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssistantMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub reasoning: String,
    #[serde(default)]
    pub thinking_blocks: Option<Vec<ThinkingBlock>>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub stopped: bool,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub compaction: Option<CompactionMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingBlock {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(default)]
    pub input: Option<u64>,
    #[serde(default)]
    pub output: Option<u64>,
    #[serde(default)]
    pub cost: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CompactionMeta {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub turns: u32,
    #[serde(default)]
    pub tool_calls: u32,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub fallback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub call: ToolCall,
    #[serde(default)]
    pub status: ToolRunStatus,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub media: Option<Vec<ToolMedia>>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub diff: Option<FileDiff>,
    #[serde(default)]
    pub data: Option<Value>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub round: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolMedia {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub removed: u32,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub column: Option<u32>,
}

/// Flat message log.  `role` is the internal tag the daemon and the original
/// app use; the payload fields are flattened into the same object.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum Message {
    User {
        #[serde(flatten)]
        data: UserMessage,
    },
    Assistant {
        #[serde(flatten)]
        data: AssistantMessage,
    },
    Tool {
        #[serde(flatten)]
        data: ToolMessage,
    },
}

impl Default for Message {
    fn default() -> Self {
        Message::User {
            data: UserMessage::default(),
        }
    }
}

impl Message {
    pub fn user(content: impl Into<String>, created_at: i64) -> Self {
        Message::User {
            data: UserMessage {
                id: new_id("msg"),
                content: content.into(),
                attachments: None,
                created_at,
            },
        }
    }

    pub fn assistant(id: impl Into<String>, created_at: i64, round: u32) -> Self {
        Message::Assistant {
            data: AssistantMessage {
                id: id.into(),
                created_at,
                round,
                ..AssistantMessage::default()
            },
        }
    }

    pub fn tool(
        call: ToolCall,
        status: ToolRunStatus,
        result: Option<String>,
        created_at: i64,
        round: u32,
    ) -> Self {
        Message::Tool {
            data: ToolMessage {
                id: new_id("tool"),
                call,
                status,
                result,
                created_at,
                round,
                ..ToolMessage::default()
            },
        }
    }

    pub fn role(&self) -> &'static str {
        match self {
            Message::User { .. } => "user",
            Message::Assistant { .. } => "assistant",
            Message::Tool { .. } => "tool",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Message::User { data } => &data.id,
            Message::Assistant { data } => &data.id,
            Message::Tool { data } => &data.id,
        }
    }

    pub fn created_at(&self) -> i64 {
        match self {
            Message::User { data } => data.created_at,
            Message::Assistant { data } => data.created_at,
            Message::Tool { data } => data.created_at,
        }
    }

    pub fn round(&self) -> u32 {
        match self {
            Message::User { .. } => 0,
            Message::Assistant { data } => data.round,
            Message::Tool { data } => data.round,
        }
    }

    pub fn assistant_ref(&self) -> Option<&AssistantMessage> {
        match self {
            Message::Assistant { data } => Some(data),
            _ => None,
        }
    }

    pub fn assistant_mut(&mut self) -> Option<&mut AssistantMessage> {
        match self {
            Message::Assistant { data } => Some(data),
            _ => None,
        }
    }

    pub fn user_ref(&self) -> Option<&UserMessage> {
        match self {
            Message::User { data } => Some(data),
            _ => None,
        }
    }

    pub fn tool_ref(&self) -> Option<&ToolMessage> {
        match self {
            Message::Tool { data } => Some(data),
            _ => None,
        }
    }

    pub fn tool_mut(&mut self) -> Option<&mut ToolMessage> {
        match self {
            Message::Tool { data } => Some(data),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatSession {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub mode: Option<AgentMode>,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub title_source: Option<String>,
    #[serde(default)]
    pub system_prompt: Option<String>,
}

impl ChatSession {
    pub fn title_or_new(&self) -> &str {
        if self.title.trim().is_empty() {
            "New conversation"
        } else {
            &self.title
        }
    }

    pub fn turns(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| matches!(m, Message::User { .. }))
            .count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersistedChats {
    #[serde(default)]
    pub sessions: Vec<ChatSession>,
    #[serde(default)]
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSetting {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "auto_approval")]
    pub approval: String,
}

fn yes() -> bool {
    true
}

fn auto_approval() -> String {
    "auto".into()
}

impl Default for ToolSetting {
    fn default() -> Self {
        Self {
            enabled: true,
            approval: auto_approval(),
        }
    }
}

pub const BUILTIN_TOOLS: &[(&str, &str)] = &[
    ("shell", "ask"),
    ("read_file", "auto"),
    ("list_files", "auto"),
    ("write_file", "auto"),
    ("edit_file", "auto"),
    ("rewrite_file", "auto"),
    ("grep", "auto"),
    ("web_search", "auto"),
    ("read_url", "auto"),
    ("git", "ask"),
    ("subagent", "ask"),
    ("skill", "auto"),
    ("ask_question", "auto"),
    ("todo_write", "auto"),
];

pub fn default_tools() -> BTreeMap<String, ToolSetting> {
    BUILTIN_TOOLS
        .iter()
        .map(|(name, approval)| {
            (
                (*name).to_string(),
                ToolSetting {
                    enabled: true,
                    approval: (*approval).to_string(),
                },
            )
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_effort")]
    pub effort: String,
    #[serde(default = "yes")]
    pub web_search_enabled: bool,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default = "crate::model::prompt::default_system_prompt")]
    pub system_prompt: String,
    #[serde(default)]
    pub workspace_prompts: HashMap<String, String>,
    #[serde(default)]
    pub providers: HashMap<String, ProviderCredentials>,
    #[serde(default = "default_search_provider")]
    pub search_provider: String,
    #[serde(default = "default_tools")]
    pub tools: BTreeMap<String, ToolSetting>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_ui_style")]
    pub ui_style: String,
    #[serde(default = "yes")]
    pub show_token_estimate: bool,
    #[serde(default)]
    pub mode: AgentMode,
    #[serde(default = "default_chat_font_size")]
    pub chat_font_size: f32,
    #[serde(default = "default_work_detail")]
    pub work_detail: String,
    #[serde(default = "yes")]
    pub auto_collapse_work: bool,
    #[serde(default = "yes")]
    pub ai_session_titles: bool,
    #[serde(default)]
    pub show_mascot: bool,
}

fn default_provider() -> String {
    "openai".into()
}
fn default_effort() -> String {
    "medium".into()
}
fn default_temperature() -> f64 {
    0.4
}
fn default_max_tokens() -> u32 {
    8192
}
fn default_search_provider() -> String {
    "duckduckgo".into()
}
fn default_theme() -> String {
    "system".into()
}
fn default_ui_style() -> String {
    "default".into()
}
fn default_chat_font_size() -> f32 {
    15.0
}
fn default_work_detail() -> String {
    "detailed".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            model: String::new(),
            effort: default_effort(),
            web_search_enabled: true,
            temperature: default_temperature(),
            max_tokens: default_max_tokens(),
            system_prompt: crate::model::prompt::default_system_prompt(),
            workspace_prompts: HashMap::new(),
            providers: HashMap::new(),
            search_provider: default_search_provider(),
            tools: default_tools(),
            theme: default_theme(),
            ui_style: default_ui_style(),
            show_token_estimate: true,
            mode: AgentMode::Build,
            chat_font_size: default_chat_font_size(),
            work_detail: default_work_detail(),
            auto_collapse_work: true,
            ai_session_titles: true,
            show_mascot: false,
        }
    }
}

impl AppSettings {
    /// Fill missing tools and clamp values exactly like `buildSettings` does.
    pub fn sanitize(mut self) -> Self {
        if !crate::model::providers::provider_exists(&self.provider) {
            self.provider = default_provider();
        }
        let tools = default_tools();
        let mut merged = BTreeMap::new();
        for (name, fallback) in tools {
            merged.insert(
                name.clone(),
                self.tools.get(&name).cloned().unwrap_or(fallback),
            );
        }
        self.tools = merged;
        self.temperature = if self.temperature.is_finite() {
            self.temperature.clamp(0.0, 2.0)
        } else {
            default_temperature()
        };
        self.max_tokens = self.max_tokens.clamp(256, 200_000);
        self.chat_font_size = if self.chat_font_size.is_finite() {
            self.chat_font_size.clamp(12.0, 22.0)
        } else {
            default_chat_font_size()
        };
        if !matches!(
            self.effort.as_str(),
            "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
        ) {
            self.effort = default_effort();
        }
        if !matches!(self.theme.as_str(), "light" | "dark" | "system") {
            self.theme = default_theme();
        }
        if self.ui_style != "glass" {
            self.ui_style = default_ui_style();
        }
        if self.work_detail != "concise" {
            self.work_detail = default_work_detail();
        }
        self
    }

    pub fn tool(&self, name: &str) -> ToolSetting {
        self.tools.get(name).cloned().unwrap_or_default()
    }

    pub fn tool_enabled(&self, name: &str) -> bool {
        if name.starts_with("mcp__") || name.starts_with("ext__") {
            return true;
        }
        self.tool(name).enabled
    }

    pub fn approval_for(&self, name: &str) -> String {
        if name.starts_with("mcp__") || name.starts_with("ext__") {
            return "auto".into();
        }
        self.tool(name).approval
    }

    pub fn has_credentials(&self) -> bool {
        crate::model::providers::has_credentials(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCredentials {
    #[serde(default)]
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub keyless: bool,
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub context: Option<u64>,
    #[serde(default)]
    pub max_output: Option<u64>,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub reasoning_options: Vec<ReasoningOption>,
    #[serde(default)]
    pub tool_call: bool,
    #[serde(default)]
    pub temperature: bool,
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub api_kind: Option<String>,
    #[serde(default)]
    pub free: bool,
    #[serde(default)]
    pub canonical_id: Option<String>,
    #[serde(default)]
    pub pricing: Option<Pricing>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Pricing {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReasoningOption {
    Effort {
        #[serde(default)]
        values: Vec<String>,
    },
    Toggle,
    BudgetTokens {
        #[serde(default)]
        min: Option<u64>,
        #[serde(default)]
        max: Option<u64>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRecord {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub last_opened: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFile {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: i64,
    #[serde(default)]
    pub binary: bool,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub base64: String,
    #[serde(default)]
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitSummary {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub entries: Vec<GitEntry>,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitEntry {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuth {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub authorized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub r#fn: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input_schema: Value,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "auto_approval")]
    pub approval: String,
    #[serde(default)]
    pub disabled_tools: Vec<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub reconnecting: bool,
    #[serde(default)]
    pub active_transport: Option<String>,
    #[serde(default)]
    pub protocol_version: Option<String>,
    #[serde(default)]
    pub server_info: Option<McpServerInfo>,
    #[serde(default)]
    pub connected_at: Option<i64>,
    #[serde(default)]
    pub tools: Vec<McpTool>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub env: Option<HashMap<String, String>>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub oauth: Option<McpOAuth>,
}

impl McpServer {
    pub fn is_usable(&self) -> bool {
        self.enabled
            && (self.status == "connected" || (self.reconnecting && !self.tools.is_empty()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInfo {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstalledSkill {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub installed_at: String,
    #[serde(default)]
    pub file_count: u64,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionSummary {
    #[serde(default)]
    pub renderer: bool,
    #[serde(default)]
    pub server: bool,
    #[serde(default)]
    pub styles: u32,
    #[serde(default)]
    pub themes: u32,
    #[serde(default)]
    pub web_patches: u32,
    #[serde(default)]
    pub server_patches: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionFinding {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionAnomaly {
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionRisk {
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub findings: Vec<ExtensionFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionThemeSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub dark: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub has_icon: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub trust: String,
    #[serde(default)]
    pub trust_revoked: Option<String>,
    #[serde(default)]
    pub risk: ExtensionRisk,
    #[serde(default)]
    pub anomalies: Vec<ExtensionAnomaly>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub installed_at: Option<String>,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub data_dir: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub summary: Option<ExtensionSummary>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub main: Option<String>,
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub themes: Vec<ExtensionThemeSpec>,
}

impl ExtensionInfo {
    pub fn is_trusted(&self) -> bool {
        self.trust == "trusted"
    }

    pub fn risk_level(&self) -> &str {
        if self.risk.level.is_empty() {
            "none"
        } else {
            &self.risk.level
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionListing {
    #[serde(default)]
    pub extensions: Vec<ExtensionInfo>,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub server_patches_supported: bool,
    #[serde(default)]
    pub server_patches_preloaded: bool,
    #[serde(default)]
    pub restart_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeployToolInfo {
    #[serde(default)]
    pub bin: String,
    #[serde(default)]
    pub pkg: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeployDetection {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub framework: String,
    #[serde(default)]
    pub package_manager: String,
    #[serde(default)]
    pub has_node_modules: bool,
    #[serde(default)]
    pub build_command: String,
    #[serde(default)]
    pub output_dir: String,
    #[serde(default)]
    pub expected_output_dir: String,
    #[serde(default)]
    pub built: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeployResult {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub site_id: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonSnapshot {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub data_dir: String,
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub shell: Option<String>,
    #[serde(default)]
    pub node: String,
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub chats: PersistedChats,
    #[serde(default)]
    pub workspace: WorkspaceInfo,
    #[serde(default)]
    pub secrets: Value,
    #[serde(default)]
    pub secrets_error: String,
    #[serde(default)]
    pub providers: Vec<ProviderStatus>,
    #[serde(default)]
    pub deploy_tools: BTreeMap<String, DeployToolInfo>,
    #[serde(default)]
    pub deploy_secrets: Value,
    #[serde(default)]
    pub migration: Value,
    #[serde(default)]
    pub model_catalog: Value,
}

// Snapshot/daemon data does not carry `role` in nested keys, so make the
// flattened enum tolerant of hand-written fixtures too.
#[allow(dead_code)]
fn _message_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Message>();
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4())
}

pub fn title_from_text(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return "New conversation".into();
    }
    let mut chars: Vec<char> = clean.chars().collect();
    if chars.len() > 56 {
        chars.truncate(56);
        let mut out: String = chars.into_iter().collect();
        out = out.trim().to_string();
        out.push('…');
        out
    } else {
        clean
    }
}
