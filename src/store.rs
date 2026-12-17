//! Application state, UI messages and the bridge to the blocking agent loop.
//!
//! Iced owns the UI thread.  A turn runs on a worker thread and pushes events
//! into a shared queue; the 40 ms `Poll` subscription drains that queue, so the
//! UI never blocks on the daemon, a provider or a tool.

use crate::agent::{self, AgentEvent, TurnHost, TurnRequest};
use crate::daemon::{self, DeployEvent, TerminalEvent};
use crate::model::ask::{self, AskAnswer, AskQuestion, AskResult};
use crate::model::conversation;
use crate::model::prompt;
use crate::model::providers;
use crate::model::todos::TodoItem;
use crate::model::types::{
    new_id, now_ms, AppSettings, Attachment, AttachmentKind, ChatSession, DaemonSnapshot,
    DeployDetection, DeployToolInfo, ExtensionListing, GitSummary, InstalledSkill, McpServer,
    Message as ChatMessage, ModelInfo, ProviderStatus, ToolCall, ToolRunStatus, Usage,
    WorkspaceEntry, WorkspaceFile, WorkspaceInfo,
};
use crate::model::usage::UsageRange;
use base64::Engine;
use iced::widget::text_editor;
use iced::{Subscription, Task, Theme};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Small UI enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    Splash,
    Ready,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatViewMode {
    Chat,
    Trajectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageTab {
    Overview,
    Models,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Providers,
    Models,
    Chat,
    Tools,
    Appearance,
    Workspace,
    Usage,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 8] = [
        SettingsTab::Providers,
        SettingsTab::Models,
        SettingsTab::Chat,
        SettingsTab::Tools,
        SettingsTab::Appearance,
        SettingsTab::Workspace,
        SettingsTab::Usage,
        SettingsTab::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Providers => "Providers",
            SettingsTab::Models => "Models",
            SettingsTab::Chat => "Chat",
            SettingsTab::Tools => "Tools",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Workspace => "Workspace",
            SettingsTab::Usage => "Usage",
            SettingsTab::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Settings,
    Workspace,
    Mcp,
    Extensions,
    Deploy,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub tone: ToastTone,
    pub at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Escape,
    Palette,
    NewChat,
    Settings,
    Terminal,
    Send,
    Stop,
    ToggleSidebar,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAction {
    ClearChat,
    DeleteChat(usize),
    ResetChats,
    ResetSettings,
    RemoveWorkspace(usize),
    DeleteExtension(usize),
    RestartDaemon,
}

#[derive(Debug, Clone)]
pub struct ConfirmState {
    pub title: String,
    pub body: String,
    pub confirm: String,
    pub tone: ToastTone,
    pub action: ConfirmAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    NewChat,
    Settings,
    Workspace,
    Mcp,
    Extensions,
    Deploy,
    Terminal,
    ToggleTheme,
    ToggleTrajectory,
    Compact,
    Clear,
    Stop,
    ToggleSidebar,
    ResetChats,
}

impl PaletteAction {
    pub fn label(self) -> &'static str {
        match self {
            PaletteAction::NewChat => "New conversation",
            PaletteAction::Settings => "Open settings",
            PaletteAction::Workspace => "Open workspace panel",
            PaletteAction::Mcp => "Open MCP servers",
            PaletteAction::Extensions => "Open extensions",
            PaletteAction::Deploy => "Deploy this project",
            PaletteAction::Terminal => "Toggle terminal",
            PaletteAction::ToggleTheme => "Switch light / dark theme",
            PaletteAction::ToggleTrajectory => "Show trajectory",
            PaletteAction::Compact => "Compact conversation",
            PaletteAction::Clear => "Clear conversation",
            PaletteAction::Stop => "Stop the running turn",
            PaletteAction::ToggleSidebar => "Toggle sidebar",
            PaletteAction::ResetChats => "Reset all conversations",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            PaletteAction::NewChat => "Ctrl N",
            PaletteAction::Settings => "Ctrl ,",
            PaletteAction::Terminal => "Ctrl J",
            PaletteAction::Compact => "/compact",
            _ => "",
        }
    }

    pub const ALL: [PaletteAction; 14] = [
        PaletteAction::NewChat,
        PaletteAction::Settings,
        PaletteAction::Workspace,
        PaletteAction::Mcp,
        PaletteAction::Extensions,
        PaletteAction::Deploy,
        PaletteAction::Terminal,
        PaletteAction::ToggleTheme,
        PaletteAction::ToggleTrajectory,
        PaletteAction::Compact,
        PaletteAction::Clear,
        PaletteAction::Stop,
        PaletteAction::ToggleSidebar,
        PaletteAction::ResetChats,
    ];
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub query: String,
    pub index: usize,
}

#[derive(Debug, Clone)]
pub struct QuestionState {
    pub call_id: String,
    pub questions: Vec<AskQuestion>,
    pub answers: Vec<AskAnswer>,
    pub index: usize,
    pub custom: Vec<String>,
    pub error: String,
}

impl QuestionState {
    pub fn from_call(call: &ToolCall) -> Option<Self> {
        let questions = ask::normalize_questions(&call.args);
        if questions.is_empty() {
            return None;
        }
        let count = questions.len();
        Some(Self {
            call_id: call.id.clone(),
            questions,
            answers: vec![AskAnswer::default(); count],
            index: 0,
            custom: vec![String::new(); count],
            error: String::new(),
        })
    }

    pub fn current(&self) -> Option<&AskQuestion> {
        self.questions.get(self.index)
    }

    pub fn toggle(&mut self, option: usize) {
        let Some(question) = self.questions.get(self.index) else {
            return;
        };
        let Some(choice) = question.options.get(option) else {
            return;
        };
        let answer = &mut self.answers[self.index];
        if let Some(position) = answer
            .selected
            .iter()
            .position(|label| label == &choice.label)
        {
            answer.selected.remove(position);
        } else if question.multi_select {
            answer.selected.push(choice.label.clone());
        } else {
            answer.selected = vec![choice.label.clone()];
        }
    }

    pub fn result(&self) -> AskResult {
        let answers = self
            .answers
            .iter()
            .enumerate()
            .map(|(index, answer)| AskAnswer {
                selected: answer.selected.clone(),
                custom: self.custom.get(index).cloned().unwrap_or_default(),
            })
            .collect();
        AskResult {
            dismissed: false,
            answers,
        }
    }
}

pub struct PreviewState {
    pub path: String,
    pub file: Option<WorkspaceFile>,
    pub editor: text_editor::Content,
    pub dirty: bool,
    pub loading: bool,
    pub error: String,
}

impl PreviewState {
    fn new() -> Self {
        Self {
            path: String::new(),
            file: None,
            editor: text_editor::Content::with_text(""),
            dirty: false,
            loading: false,
            error: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TerminalState {
    pub open: bool,
    pub input: String,
    pub output: Vec<crate::model::ansi::AnsiLine>,
    pub cwd: String,
    pub running: Option<Arc<AtomicBool>>,
    pub exit: Option<(i32, String)>,
}

impl TerminalState {
    fn new(cwd: String) -> Self {
        Self {
            open: false,
            input: String::new(),
            output: Vec::new(),
            cwd,
            running: None,
            exit: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeployState {
    pub provider: String,
    pub token: String,
    pub detection: Option<DeployDetection>,
    pub logs: Vec<(String, String)>,
    pub running: bool,
    pub url: String,
    pub error: String,
    pub stop: Option<Arc<AtomicBool>>,
}

impl Default for DeployState {
    fn default() -> Self {
        Self {
            provider: "netlify".into(),
            token: String::new(),
            detection: None,
            logs: Vec::new(),
            running: false,
            url: String::new(),
            error: String::new(),
            stop: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Event queue
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum AppEvent {
    Agent(AgentEvent),
    Terminal(TerminalEvent),
    Deploy(DeployEvent),
    Toast(String, ToastTone),
    TitleReady {
        session_id: String,
        title: String,
    },
    Compacted {
        session_id: String,
        summary: String,
        trigger: String,
        files: Vec<String>,
        turns: u32,
        tool_calls: u32,
    },
    WorkspaceRefreshed(Box<WorkspaceInfo>),
    ModelsLoaded {
        provider: String,
        models: Vec<ModelInfo>,
        note: String,
    },
    ProvidersLoaded(Vec<ProviderStatus>),
    SettingsSaved(Box<crate::model::types::AppSettings>),
    ChatsSaved(Result<(), String>),
    FileLoaded(Box<WorkspaceFile>),
    TreeLoaded {
        entries: Vec<WorkspaceEntry>,
        workspace: Option<Box<WorkspaceInfo>>,
    },
    GitLoaded(Box<GitSummary>),
    McpLoaded(Vec<McpServer>),
    SkillsLoaded(Vec<InstalledSkill>),
    ExtensionsLoaded(Box<ExtensionListing>),
    DeployDetected(Box<DeployDetection>),
    InstructionsLoaded {
        file: String,
        content: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct EventQueue {
    inner: Arc<Mutex<VecDeque<AppEvent>>>,
}

impl EventQueue {
    pub fn push(&self, event: AppEvent) {
        if let Ok(mut queue) = self.inner.lock() {
            queue.push_back(event);
        }
    }

    pub fn drain(&self) -> Vec<AppEvent> {
        let mut out = Vec::new();
        if let Ok(mut queue) = self.inner.lock() {
            out.extend(queue.drain(..));
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.inner
            .lock()
            .map(|queue| queue.is_empty())
            .unwrap_or(true)
    }
}

/// Shared handles for one running turn.
pub struct Run {
    pub session_id: String,
    pub stop: Arc<AtomicBool>,
    pub approval: Arc<Mutex<Option<mpsc::Sender<bool>>>>,
    pub question: Arc<Mutex<Option<mpsc::Sender<AskResult>>>>,
    pub started: Instant,
}

impl Run {
    fn resolve_approval(&self, allow: bool) {
        if let Ok(mut slot) = self.approval.lock() {
            if let Some(sender) = slot.take() {
                let _ = sender.send(allow);
            }
        }
    }

    fn resolve_question(&self, result: AskResult) {
        if let Ok(mut slot) = self.question.lock() {
            if let Some(sender) = slot.take() {
                let _ = sender.send(result);
            }
        }
    }
}

struct Bridge {
    events: EventQueue,
    stop: Arc<AtomicBool>,
    approval: Arc<Mutex<Option<mpsc::Sender<bool>>>>,
    question: Arc<Mutex<Option<mpsc::Sender<AskResult>>>>,
}

impl TurnHost for Bridge {
    fn stopped(&self, _session_id: &str) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn wait_approval(&self, _session_id: &str, _call: &ToolCall) -> bool {
        let (sender, receiver) = mpsc::channel();
        if let Ok(mut slot) = self.approval.lock() {
            *slot = Some(sender);
        }
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return false;
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(answer) => return answer,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    fn ask(&self, _session_id: &str, _call_id: &str, _questions: &[AskQuestion]) -> AskResult {
        let (sender, receiver) = mpsc::channel();
        if let Ok(mut slot) = self.question.lock() {
            *slot = Some(sender);
        }
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return AskResult {
                    dismissed: true,
                    answers: Vec::new(),
                };
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return AskResult {
                        dismissed: true,
                        answers: Vec::new(),
                    }
                }
            }
        }
    }

    fn emit(&self, event: AgentEvent) {
        self.events.push(AppEvent::Agent(event));
    }
}

// ---------------------------------------------------------------------------
// Message
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Message {
    Noop,
    Poll,
    SplashDone,
    Boot(Result<Box<DaemonSnapshot>, String>),
    RetryBoot,
    Shortcut(Shortcut),
    WindowFileDropped(PathBuf),
    WindowFileHovered(bool),

    // Sidebar and navigation.
    ToggleSidebar,
    NewChat,
    SelectChat(usize),
    DeleteChat(usize),
    SearchChanged(String),
    ViewMode(ChatViewMode),

    // Composer.
    ComposerAction(text_editor::Action),
    SetComposer(String),
    Send,
    Stop,
    AttachFile,
    RemoveAttachment(usize),
    OpenPalette,
    PaletteQuery(String),
    PaletteMove(i32),
    PaletteRun(usize),
    ClosePalette,

    // Approvals and questions.
    ApproveTool { call_id: String, allow: bool },
    QuestionToggle(usize),
    QuestionCustom(usize, String),
    QuestionGo(isize),
    QuestionSubmit,
    QuestionDismiss,

    // Modals and confirmations.
    OpenModal(Modal),
    CloseModal,
    SettingsTab(SettingsTab),
    Confirm(ConfirmAction),
    CancelConfirm,
    DismissToast(u64),
    Copy(String),
    OpenLink(String),
    ToggleExpand(String),
    SetUsageRange(UsageRange),
    SetUsageTab(UsageTab),
    SystemTheme(iced::theme::Mode),
    OpenSettings(SettingsTab),

    // Settings.
    SetProvider(String),
    SetModel(String),
    SetEffort(String),
    SetPermission(String),
    SetTheme(String),
    SetUiStyle(String),
    SetTemperature(f64),
    SetMaxTokens(u32),
    SetChatFontSize(f32),
    SetWorkDetail(String),
    SetAutoCollapse(bool),
    SetAiTitles(bool),
    SetShowMascot(bool),
    SetShowTokens(bool),
    SetWebSearch(bool),
    SetSearchProvider(String),
    SetMode(crate::model::types::AgentMode),
    SetToolEnabled(String, bool),
    SetToolApproval(String, String),
    ProviderKeyChanged(String),
    SaveProviderKey,
    SearchKeyChanged(String),
    SaveSearchKey,
    CustomBaseChanged(String),
    SaveCustomBase,
    SystemPromptAction(text_editor::Action),
    SaveSystemPrompt,
    ResetSettings,
    ResetChats,

    // Workspace.
    WorkspacePathChanged(String),
    OpenWorkspace(String),
    ForgetWorkspace,
    RemoveWorkspace(usize),
    RefreshWorkspace,
    SelectWorkspaceEntry(String),
    PreviewAction(text_editor::Action),
    SaveFile,
    NewFilePrompt,
    NewFolderPrompt,
    CreateWorkspaceEntry,
    DeleteFilePrompt,
    GitRefresh,
    GitAction(&'static str),
    GitMessageChanged(String),

    // Terminal.
    ToggleTerminal,
    TerminalInputChanged(String),
    TerminalRun,
    TerminalClear,
    TerminalStop,
    OpenTerminalAt(String),

    // MCP.
    McpToggle(String),
    McpConnect(String),
    McpDisconnect(String),
    McpAuthorize(String),
    McpLogout(String),
    McpEditorAction(text_editor::Action),
    McpSave,

    // Extensions.
    ExtensionsRefresh,
    ToggleExtension(usize),
    TrustExtension(usize),
    UntrustExtension(usize),
    RemoveExtension(usize),
    ReloadExtensions,
    RestartDaemon,

    // Deploy.
    DeployProvider(String),
    DeployTokenChanged(String),
    DeployDetect,
    DeployStart,
    DeployStop,
    SaveDeployCredentials,

    // Internal data loads.
    Event(AppEvent),
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

pub struct App {
    pub boot: Boot,
    pub boot_error: String,
    pub splash_done: bool,

    pub settings: AppSettings,
    pub chats: Vec<ChatSession>,
    pub active_id: Option<String>,
    pub providers: Vec<ProviderStatus>,
    pub models: HashMap<String, Vec<ModelInfo>>,
    pub model_note: HashMap<String, String>,
    pub workspace: WorkspaceInfo,
    pub tree: Vec<WorkspaceEntry>,
    pub project_instructions: Option<(String, String)>,
    pub mcp: Vec<McpServer>,
    pub skills: Vec<InstalledSkill>,
    pub extensions: ExtensionListing,
    pub git: GitSummary,
    pub deploy_tools: BTreeMap<String, DeployToolInfo>,
    pub platform: String,
    pub shell: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,

    pub view: ChatViewMode,
    pub sidebar_collapsed: bool,
    pub search: String,
    pub composer: text_editor::Content,
    pub composer_empty: bool,
    pub attachments: Vec<Attachment>,
    pub system_prompt_editor: text_editor::Content,
    pub mcp_editor: text_editor::Content,

    pub modal: Option<Modal>,
    pub settings_tab: SettingsTab,
    pub confirm: Option<ConfirmState>,
    pub palette: Option<Palette>,
    pub question: Option<QuestionState>,
    pub todos: Vec<TodoItem>,
    pub toasts: Vec<Toast>,
    pub toast_seq: u64,

    pub running: Option<Run>,
    pub events: EventQueue,
    pub pending_run: Option<String>,
    pub title_jobs: HashSet<String>,

    pub terminal: TerminalState,
    pub preview: PreviewState,
    pub deploy: DeployState,
    pub deploy_detected: bool,
    pub expanded: HashSet<String>,
    pub usage_range: UsageRange,
    pub usage_tab: UsageTab,
    pub system_dark: bool,

    pub workspace_path: String,
    pub provider_key: String,
    pub search_key: String,
    pub custom_base: String,
    pub git_message: String,
    pub pending_new_entry: Option<bool>,

    pub sidebar_hover: Option<String>,
    pub scroll_to_bottom: bool,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let events = EventQueue::default();
        let mut app = Self {
            boot: Boot::Splash,
            boot_error: String::new(),
            splash_done: false,
            settings: AppSettings::default(),
            chats: Vec::new(),
            active_id: None,
            providers: Vec::new(),
            models: HashMap::new(),
            model_note: HashMap::new(),
            workspace: WorkspaceInfo::default(),
            tree: Vec::new(),
            project_instructions: None,
            mcp: Vec::new(),
            skills: Vec::new(),
            extensions: ExtensionListing::default(),
            git: GitSummary::default(),
            deploy_tools: BTreeMap::new(),
            platform: std::env::consts::OS.to_string(),
            shell: String::new(),
            os: String::new(),
            arch: std::env::consts::ARCH.to_string(),
            data_dir: String::new(),
            view: ChatViewMode::Chat,
            sidebar_collapsed: false,
            search: String::new(),
            composer: text_editor::Content::with_text(""),
            composer_empty: true,
            attachments: Vec::new(),
            system_prompt_editor: text_editor::Content::with_text(""),
            mcp_editor: text_editor::Content::with_text("[]"),
            modal: None,
            settings_tab: SettingsTab::Providers,
            confirm: None,
            palette: None,
            question: None,
            todos: Vec::new(),
            toasts: Vec::new(),
            toast_seq: 0,
            running: None,
            events,
            pending_run: None,
            title_jobs: HashSet::new(),
            terminal: TerminalState::new(String::new()),
            preview: PreviewState::new(),
            deploy: DeployState::default(),
            deploy_detected: false,
            expanded: HashSet::new(),
            usage_range: UsageRange::Days30,
            usage_tab: UsageTab::Overview,
            system_dark: false,
            workspace_path: String::new(),
            provider_key: String::new(),
            search_key: String::new(),
            custom_base: String::new(),
            git_message: String::new(),
            pending_new_entry: None,
            sidebar_hover: None,
            scroll_to_bottom: false,
        };
        app.system_prompt_editor =
            text_editor::Content::with_text(&app.settings.system_prompt.clone());
        let mut tasks = vec![
            Task::perform(
                async move { daemon::state().map(Box::new).map_err(|error| error.message) },
                Message::Boot,
            ),
            Task::perform(
                async { std::thread::sleep(Duration::from_millis(900)) },
                |_| Message::SplashDone,
            ),
            iced::system::theme().map(Message::SystemTheme),
        ];
        if let Ok(path) = std::env::var("CREATECODE_WORKSPACE") {
            let path = path.clone();
            app.workspace_path = path.clone();
            tasks.push(Task::perform(async move { path }, |path| {
                Message::OpenWorkspace(path)
            }));
        }
        (app, Task::batch(tasks))
    }

    // -- accessors ---------------------------------------------------------

    pub fn active(&self) -> Option<&ChatSession> {
        let id = self.active_id.as_deref()?;
        self.chats.iter().find(|session| session.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut ChatSession> {
        let id = self.active_id.clone()?;
        self.chats.iter_mut().find(|session| session.id == id)
    }

    pub fn active_model(&self) -> Option<&ModelInfo> {
        let provider = self.settings.provider.as_str();
        let model = self.settings.model.as_str();
        self.models
            .get(provider)
            .and_then(|list| list.iter().find(|entry| entry.id == model))
    }

    pub fn model_info(&self, provider: &str, model: &str) -> Option<ModelInfo> {
        self.models
            .get(provider)
            .and_then(|list| list.iter().find(|entry| entry.id == model))
            .cloned()
            .or_else(|| {
                providers::fallback_models(provider)
                    .into_iter()
                    .find(|entry| entry.id == model)
            })
    }

    pub fn model_options(&self) -> Vec<ModelInfo> {
        let provider = &self.settings.provider;
        if let Some(list) = self.models.get(provider).filter(|list| !list.is_empty()) {
            return list.clone();
        }
        providers::fallback_models(provider)
    }

    pub fn configured(&self) -> bool {
        self.providers
            .iter()
            .find(|entry| entry.id == self.settings.provider)
            .map(|entry| entry.configured)
            .unwrap_or_else(|| {
                providers::provider(&self.settings.provider)
                    .map(|entry| entry.keyless)
                    .unwrap_or(false)
            })
    }

    pub fn running_session(&self) -> Option<&str> {
        self.running.as_ref().map(|run| run.session_id.as_str())
    }

    pub fn is_streaming(&self) -> bool {
        self.running.is_some()
    }

    pub fn filtered_chats(&self) -> Vec<(usize, &ChatSession)> {
        let needle = self.search.trim().to_lowercase();
        self.chats
            .iter()
            .enumerate()
            .filter(|(_, session)| {
                needle.is_empty()
                    || session.title.to_lowercase().contains(&needle)
                    || session.messages.iter().any(|message| match message {
                        ChatMessage::User { data } => data.content.to_lowercase().contains(&needle),
                        _ => false,
                    })
            })
            .collect()
    }

    pub fn context(&self) -> (u64, u64, u32) {
        let messages = self
            .active()
            .map(|session| session.messages.as_slice())
            .unwrap_or(&[]);
        conversation::get_context_usage(messages, self.active_model())
    }

    pub fn theme(&self) -> Theme {
        crate::ui::theme::theme(self)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(Duration::from_millis(40)).map(|_| Message::Poll),
            iced::system::theme_changes().map(Message::SystemTheme),
            iced::keyboard::listen().map(|event| {
                if let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = event {
                    use iced::keyboard::key::Named;
                    use iced::keyboard::Key;
                    if matches!(key, Key::Named(Named::Escape)) {
                        return Message::Shortcut(Shortcut::Escape);
                    }
                    if modifiers.command() {
                        if let Key::Character(value) = &key {
                            match value.to_lowercase().as_str() {
                                "k" => return Message::Shortcut(Shortcut::Palette),
                                "n" => return Message::Shortcut(Shortcut::NewChat),
                                "," => return Message::Shortcut(Shortcut::Settings),
                                "j" | "`" => return Message::Shortcut(Shortcut::Terminal),
                                "b" => return Message::Shortcut(Shortcut::ToggleSidebar),
                                "m" => return Message::Shortcut(Shortcut::Compact),
                                "." => return Message::Shortcut(Shortcut::Stop),
                                _ => {}
                            }
                        }
                        if matches!(key, Key::Named(Named::Enter)) {
                            return Message::Shortcut(Shortcut::Send);
                        }
                    }
                    Message::Noop
                } else {
                    Message::Noop
                }
            }),
            iced::window::events().map(|(_, event)| match event {
                iced::window::Event::FileDropped(path) => Message::WindowFileDropped(path),
                iced::window::Event::FileHovered(_) => Message::WindowFileHovered(true),
                iced::window::Event::FilesHoveredLeft => Message::WindowFileHovered(false),
                _ => Message::Noop,
            }),
        ])
    }

    // -- update ------------------------------------------------------------

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Noop => Task::none(),
            Message::Poll => self.poll(),
            Message::SplashDone => {
                self.splash_done = true;
                Task::none()
            }
            Message::Boot(Ok(snapshot)) => self.boot(snapshot),
            Message::Boot(Err(error)) => {
                self.boot = Boot::Error;
                self.boot_error = error;
                Task::none()
            }
            Message::RetryBoot => {
                self.boot = Boot::Splash;
                self.boot_error.clear();
                Task::perform(
                    async move { daemon::state().map(Box::new).map_err(|error| error.message) },
                    Message::Boot,
                )
            }
            Message::Shortcut(shortcut) => self.shortcut(shortcut),
            Message::WindowFileDropped(path) => self.attach_path(path),
            Message::WindowFileHovered(_) => Task::none(),

            Message::ToggleSidebar => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                Task::none()
            }
            Message::NewChat => {
                self.new_chat();
                Task::none()
            }
            Message::SelectChat(index) => {
                if let Some(session) = self.chats.get(index) {
                    self.active_id = Some(session.id.clone());
                    self.view = ChatViewMode::Chat;
                    self.todos.clear();
                    self.persist();
                    self.ensure_models_for(ProviderSelection::Session)
                } else {
                    Task::none()
                }
            }
            Message::DeleteChat(index) => {
                if let Some(session) = self.chats.get(index) {
                    self.confirm = Some(ConfirmState {
                        title: "Delete this conversation?".into(),
                        body: format!(
                            "\"{}\" will be removed from your local history. Workspace files are not touched.",
                            session.title_or_new()
                        ),
                        confirm: "Delete conversation".into(),
                        tone: ToastTone::Danger,
                        action: ConfirmAction::DeleteChat(index),
                    });
                }
                Task::none()
            }
            Message::SearchChanged(value) => {
                self.search = value;
                Task::none()
            }
            Message::ViewMode(view) => {
                self.view = view;
                Task::none()
            }

            Message::ComposerAction(action) => {
                self.composer.perform(action);
                self.composer_empty = self.composer.text().trim().is_empty();
                Task::none()
            }
            Message::SetComposer(text) => {
                self.composer = text_editor::Content::with_text(&text);
                self.composer_empty = text.trim().is_empty();
                Task::none()
            }
            Message::Send => self.send(),
            Message::Stop => {
                if let Some(run) = &self.running {
                    run.stop.store(true, Ordering::Relaxed);
                    run.resolve_approval(false);
                    run.resolve_question(AskResult {
                        dismissed: true,
                        answers: Vec::new(),
                    });
                }
                self.toast("Stopping…", ToastTone::Info);
                Task::none()
            }
            Message::AttachFile => {
                self.toast(
                    "Drag a file into the window to attach it, or use the workspace panel.",
                    ToastTone::Info,
                );
                Task::none()
            }
            Message::RemoveAttachment(index) => {
                if index < self.attachments.len() {
                    self.attachments.remove(index);
                }
                Task::none()
            }
            Message::OpenPalette => {
                self.palette = Some(Palette {
                    query: String::new(),
                    index: 0,
                });
                Task::none()
            }
            Message::PaletteQuery(value) => {
                if let Some(palette) = &mut self.palette {
                    palette.query = value;
                    palette.index = 0;
                }
                Task::none()
            }
            Message::PaletteMove(delta) => {
                let len = self.palette_matches().len();
                if let Some(palette) = &mut self.palette {
                    if len > 0 {
                        let next = palette.index as i32 + delta;
                        palette.index = ((next % len as i32) + len as i32) as usize % len;
                    }
                }
                Task::none()
            }
            Message::PaletteRun(index) => {
                let matches = self.palette_matches();
                let action = matches.get(index).copied().map(|(_, action)| action);
                self.palette = None;
                match action {
                    Some(action) => self.run_palette(action),
                    None => Task::none(),
                }
            }
            Message::ClosePalette => {
                self.palette = None;
                Task::none()
            }

            Message::ApproveTool { call_id, allow } => {
                if let Some(run) = &self.running {
                    if run
                        .approval
                        .lock()
                        .map(|slot| slot.is_some())
                        .unwrap_or(false)
                    {
                        run.resolve_approval(allow);
                    }
                }
                let _ = call_id;
                Task::none()
            }
            Message::QuestionToggle(option) => {
                if let Some(question) = &mut self.question {
                    question.toggle(option);
                }
                Task::none()
            }
            Message::QuestionCustom(index, value) => {
                if let Some(question) = &mut self.question {
                    if let Some(slot) = question.custom.get_mut(index) {
                        *slot = value;
                    }
                }
                Task::none()
            }
            Message::QuestionGo(delta) => {
                if let Some(question) = &mut self.question {
                    let len = question.questions.len() as i64;
                    let next =
                        (question.index as i64 + delta as i64).clamp(0, len.saturating_sub(1));
                    question.index = next as usize;
                }
                Task::none()
            }
            Message::QuestionSubmit => {
                if let Some(question) = &self.question {
                    let mut result = question.result();
                    result.dismissed = false;
                    if let Some(run) = &self.running {
                        run.resolve_question(result);
                    }
                }
                self.question = None;
                Task::none()
            }
            Message::QuestionDismiss => {
                if let Some(run) = &self.running {
                    run.resolve_question(AskResult {
                        dismissed: true,
                        answers: Vec::new(),
                    });
                }
                self.question = None;
                Task::none()
            }

            Message::OpenModal(modal) => {
                self.modal = Some(modal);
                match modal {
                    Modal::Settings => {
                        self.provider_key.clear();
                        self.custom_base =
                            providers::base_url(&self.settings, &self.settings.provider);
                    }
                    Modal::Mcp => {
                        self.mcp_editor = text_editor::Content::with_text(
                            &serde_json::to_string_pretty(&self.mcp).unwrap_or_default(),
                        );
                    }
                    Modal::Deploy => {
                        self.deploy_detected = false;
                        self.deploy.error.clear();
                    }
                    Modal::Workspace => {
                        self.workspace_path = self.workspace.root.clone();
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::CloseModal => {
                self.modal = None;
                Task::none()
            }
            Message::SettingsTab(tab) => {
                self.settings_tab = tab;
                Task::none()
            }
            Message::Confirm(action) => {
                self.confirm = None;
                self.run_confirm(action)
            }
            Message::CancelConfirm => {
                self.confirm = None;
                Task::none()
            }
            Message::DismissToast(id) => {
                self.toasts.retain(|toast| toast.id != id);
                Task::none()
            }
            Message::Copy(text) => {
                self.toast("Copied.", ToastTone::Info);
                iced::clipboard::write(text)
            }
            Message::OpenLink(url) => {
                std::thread::spawn(move || {
                    let _ = open::that(url);
                });
                Task::none()
            }
            Message::ToggleExpand(id) => {
                if !self.expanded.remove(&id) {
                    self.expanded.insert(id);
                }
                Task::none()
            }
            Message::SetUsageRange(range) => {
                self.usage_range = range;
                Task::none()
            }
            Message::SetUsageTab(tab) => {
                self.usage_tab = tab;
                Task::none()
            }
            Message::SystemTheme(mode) => {
                self.system_dark = matches!(mode, iced::theme::Mode::Dark);
                Task::none()
            }
            Message::OpenSettings(tab) => {
                self.settings_tab = tab;
                self.modal = Some(Modal::Settings);
                Task::none()
            }

            Message::SetProvider(provider) => {
                if self.settings.provider == provider {
                    return Task::none();
                }
                self.settings.provider = provider.clone();
                self.settings.model = self
                    .models
                    .get(&provider)
                    .and_then(|list| list.first())
                    .map(|model| model.id.clone())
                    .or_else(|| {
                        providers::fallback_models(&provider)
                            .first()
                            .map(|model| model.id.clone())
                    })
                    .unwrap_or_default();
                self.save_setting(json!({
                    "provider": self.settings.provider,
                    "model": self.settings.model
                }));
                self.ensure_models_for(ProviderSelection::Provider)
            }
            Message::SetModel(model) => {
                self.settings.model = model.clone();
                let provider = self.settings.provider.clone();
                if let Some(session) = self.active_mut() {
                    session.model = Some(model.clone());
                    session.provider = Some(provider);
                }
                self.save_setting(json!({"model": model}));
                Task::none()
            }
            Message::SetEffort(effort) => {
                self.settings.effort = effort.clone();
                self.save_setting(json!({"effort": effort}));
                Task::none()
            }
            Message::SetPermission(mode) => {
                self.settings.tools = providers::permission_tools(&self.settings.tools, &mode);
                self.save_setting(json!({"tools": self.settings.tools}));
                Task::none()
            }
            Message::SetTheme(theme) => {
                self.settings.theme = theme.clone();
                self.save_setting(json!({"theme": theme}));
                Task::none()
            }
            Message::SetUiStyle(style) => {
                self.settings.ui_style = style.clone();
                self.save_setting(json!({"uiStyle": style}));
                Task::none()
            }
            Message::SetTemperature(value) => {
                self.settings.temperature = value;
                self.save_setting(json!({"temperature": value}));
                Task::none()
            }
            Message::SetMaxTokens(value) => {
                self.settings.max_tokens = value;
                self.save_setting(json!({"maxTokens": value}));
                Task::none()
            }
            Message::SetChatFontSize(value) => {
                self.settings.chat_font_size = value;
                self.save_setting(json!({"chatFontSize": value}));
                Task::none()
            }
            Message::SetWorkDetail(detail) => {
                self.settings.work_detail = detail.clone();
                self.save_setting(json!({"workDetail": detail}));
                Task::none()
            }
            Message::SetAutoCollapse(value) => {
                self.settings.auto_collapse_work = value;
                self.save_setting(json!({"autoCollapseWork": value}));
                Task::none()
            }
            Message::SetAiTitles(value) => {
                self.settings.ai_session_titles = value;
                self.save_setting(json!({"aiSessionTitles": value}));
                Task::none()
            }
            Message::SetShowMascot(value) => {
                self.settings.show_mascot = value;
                self.save_setting(json!({"showMascot": value}));
                Task::none()
            }
            Message::SetShowTokens(value) => {
                self.settings.show_token_estimate = value;
                self.save_setting(json!({"showTokenEstimate": value}));
                Task::none()
            }
            Message::SetWebSearch(value) => {
                self.settings.web_search_enabled = value;
                self.save_setting(json!({"webSearchEnabled": value}));
                Task::none()
            }
            Message::SetSearchProvider(value) => {
                self.settings.search_provider = value.clone();
                self.save_setting(json!({"searchProvider": value}));
                Task::none()
            }
            Message::SetMode(mode) => {
                self.settings.mode = mode;
                if let Some(session) = self.active_mut() {
                    session.mode = Some(mode);
                }
                self.save_setting(json!({"mode": mode}));
                Task::none()
            }
            Message::SetToolEnabled(name, enabled) => {
                let tool = self.settings.tools.entry(name.clone()).or_insert_with(|| {
                    crate::model::types::ToolSetting {
                        enabled: true,
                        approval: "auto".into(),
                    }
                });
                tool.enabled = enabled;
                let tools = self.settings.tools.clone();
                self.save_setting(json!({"tools": tools}));
                Task::none()
            }
            Message::SetToolApproval(name, approval) => {
                let tool = self.settings.tools.entry(name.clone()).or_insert_with(|| {
                    crate::model::types::ToolSetting {
                        enabled: true,
                        approval: "auto".into(),
                    }
                });
                tool.approval = approval;
                let tools = self.settings.tools.clone();
                self.save_setting(json!({"tools": tools}));
                Task::none()
            }
            Message::ProviderKeyChanged(value) => {
                self.provider_key = value;
                Task::none()
            }
            Message::SaveProviderKey => {
                let provider = self.settings.provider.clone();
                let key = self.provider_key.clone();
                let events = self.events.clone();
                std::thread::spawn(move || {
                    match daemon::set_provider_key(&provider, &key) {
                        Ok(_) => events.push(AppEvent::Toast(
                            "Provider key saved.".into(),
                            ToastTone::Success,
                        )),
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    }
                    events.push(AppEvent::ProvidersLoaded(
                        daemon::providers().unwrap_or_default(),
                    ));
                });
                self.provider_key.clear();
                Task::none()
            }
            Message::SearchKeyChanged(value) => {
                self.search_key = value;
                Task::none()
            }
            Message::SaveSearchKey => {
                let key = self.search_key.clone();
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::set_search_key(&key) {
                    Ok(_) => events.push(AppEvent::Toast(
                        "Search key saved.".into(),
                        ToastTone::Success,
                    )),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                self.search_key.clear();
                Task::none()
            }
            Message::CustomBaseChanged(value) => {
                self.custom_base = value;
                Task::none()
            }
            Message::SaveCustomBase => {
                let provider = self.settings.provider.clone();
                let base = self.custom_base.clone();
                let events = self.events.clone();
                let worker_provider = provider.clone();
                std::thread::spawn(move || {
                    let fields = json!({"baseUrl": base});
                    match daemon::set_deploy_credentials(&worker_provider, &fields) {
                        _ => events.push(AppEvent::Toast(
                            "Endpoint updated.".into(),
                            ToastTone::Success,
                        )),
                    }
                });
                let mut entry = crate::model::types::ProviderCredentials::default();
                entry.base_url = Some(self.custom_base.clone());
                self.settings.providers.insert(provider, entry);
                self.save_setting(json!({"providers": self.settings.providers}));
                Task::none()
            }
            Message::SystemPromptAction(action) => {
                self.system_prompt_editor.perform(action);
                Task::none()
            }
            Message::SaveSystemPrompt => {
                self.settings.system_prompt = self.system_prompt_editor.text();
                let value = self.settings.system_prompt.clone();
                self.save_setting(json!({"systemPrompt": value}));
                self.toast("System prompt saved.", ToastTone::Success);
                Task::none()
            }
            Message::ResetSettings => {
                self.confirm = Some(ConfirmState {
                    title: "Reset every setting?".into(),
                    body: "Provider keys, chats, workspaces and installed extensions are kept. Only preferences return to their defaults."
                        .into(),
                    confirm: "Reset settings".into(),
                    tone: ToastTone::Danger,
                    action: ConfirmAction::ResetSettings,
                });
                Task::none()
            }
            Message::ResetChats => {
                self.confirm = Some(ConfirmState {
                    title: "Reset all conversations?".into(),
                    body: "Every conversation in your local history will be removed. Workspace files and settings are kept."
                        .into(),
                    confirm: "Reset conversations".into(),
                    tone: ToastTone::Danger,
                    action: ConfirmAction::ResetChats,
                });
                Task::none()
            }

            Message::WorkspacePathChanged(value) => {
                self.workspace_path = value;
                Task::none()
            }
            Message::OpenWorkspace(path) => {
                let path = path.trim().to_string();
                if path.is_empty() {
                    return Task::none();
                }
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::add_workspace(&path) {
                    Ok(value) => {
                        if let Ok(workspace) = serde_json::from_value::<WorkspaceInfo>(
                            value.get("workspace").cloned().unwrap_or(value),
                        ) {
                            events.push(AppEvent::WorkspaceRefreshed(Box::new(workspace)));
                        }
                        events.push(AppEvent::Toast(
                            "Workspace opened.".into(),
                            ToastTone::Success,
                        ));
                    }
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::ForgetWorkspace => {
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::forget_workspace() {
                    Ok(workspace) => events.push(AppEvent::WorkspaceRefreshed(Box::new(workspace))),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::RemoveWorkspace(index) => {
                let path = self
                    .workspace
                    .workspaces
                    .get(index)
                    .map(|entry| entry.path.clone());
                if let Some(path) = path {
                    let events = self.events.clone();
                    std::thread::spawn(move || match daemon::remove_workspace(&path) {
                        Ok(workspace) => {
                            events.push(AppEvent::WorkspaceRefreshed(Box::new(workspace)))
                        }
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    });
                }
                Task::none()
            }
            Message::RefreshWorkspace => self.refresh_workspace(),
            Message::SelectWorkspaceEntry(path) => {
                self.preview.path = path.clone();
                self.preview.loading = true;
                self.preview.error.clear();
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::read_workspace_file(&path) {
                    Ok(file) => events.push(AppEvent::FileLoaded(Box::new(file))),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::PreviewAction(action) => {
                self.preview.editor.perform(action);
                self.preview.dirty = true;
                Task::none()
            }
            Message::SaveFile => {
                let path = self.preview.path.clone();
                let content = self.preview.editor.text();
                let events = self.events.clone();
                std::thread::spawn(
                    move || match daemon::write_workspace_file(&path, &content) {
                        Ok(_) => {
                            events.push(AppEvent::Toast("File saved.".into(), ToastTone::Success))
                        }
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    },
                );
                self.preview.dirty = false;
                Task::none()
            }
            Message::NewFilePrompt => {
                self.pending_new_entry = Some(false);
                self.toast(
                    "Type the new file path in the workspace field, then press Create.",
                    ToastTone::Info,
                );
                Task::none()
            }
            Message::NewFolderPrompt => {
                self.pending_new_entry = Some(true);
                self.toast(
                    "Type the new folder path in the workspace field, then press Create.",
                    ToastTone::Info,
                );
                Task::none()
            }
            Message::CreateWorkspaceEntry => {
                let Some(is_dir) = self.pending_new_entry else {
                    self.toast("Choose New file or New folder first.", ToastTone::Info);
                    return Task::none();
                };
                let path = self.workspace_path.trim().to_string();
                if path.is_empty() {
                    self.toast(
                        "Type a path in the workspace field first.",
                        ToastTone::Warning,
                    );
                    return Task::none();
                }
                let kind = if is_dir { "dir" } else { "file" };
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::create_workspace_entry(&path, kind) {
                    Ok(_) => events.push(AppEvent::Toast("Created.".into(), ToastTone::Success)),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                self.pending_new_entry = None;
                self.refresh_workspace()
            }
            Message::DeleteFilePrompt => {
                let path = self.preview.path.clone();
                if path.is_empty() {
                    return Task::none();
                }
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::delete_workspace_entry(&path) {
                    Ok(_) => events.push(AppEvent::Toast("Deleted.".into(), ToastTone::Success)),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                self.refresh_workspace()
            }
            Message::GitRefresh => {
                let events = self.events.clone();
                std::thread::spawn(move || {
                    if let Ok(summary) = daemon::git_summary() {
                        events.push(AppEvent::GitLoaded(Box::new(summary)));
                    }
                });
                Task::none()
            }
            Message::GitAction(action) => {
                let message = self.git_message.clone();
                let args = match action {
                    "commit" => json!({"message": message}),
                    "status" => json!({}),
                    _ => json!({}),
                };
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::run_git(action, &args, "build") {
                    Ok(_) => {
                        events.push(AppEvent::Toast("Git updated.".into(), ToastTone::Success));
                        if let Ok(summary) = daemon::git_summary() {
                            events.push(AppEvent::GitLoaded(Box::new(summary)));
                        }
                    }
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::GitMessageChanged(value) => {
                self.git_message = value;
                Task::none()
            }

            Message::ToggleTerminal => {
                self.terminal.open = !self.terminal.open;
                if self.terminal.cwd.is_empty() {
                    self.terminal.cwd = self.workspace.root.clone();
                }
                Task::none()
            }
            Message::TerminalInputChanged(value) => {
                self.terminal.input = value;
                Task::none()
            }
            Message::TerminalRun => self.run_terminal(None),
            Message::OpenTerminalAt(command) => self.run_terminal(Some(command)),
            Message::TerminalClear => {
                self.terminal.output.clear();
                self.terminal.exit = None;
                Task::none()
            }
            Message::TerminalStop => {
                if let Some(stop) = &self.terminal.running {
                    stop.store(true, Ordering::Relaxed);
                }
                Task::none()
            }

            Message::McpToggle(id) => {
                let server = self.mcp.iter().find(|server| server.id == id);
                if let Some(server) = server {
                    let action = if server.status == "connected" {
                        "disconnect"
                    } else {
                        "connect"
                    };
                    let events = self.events.clone();
                    std::thread::spawn(move || match daemon::mcp_action(&id, action) {
                        Ok(servers) => events.push(AppEvent::McpLoaded(servers)),
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    });
                }
                Task::none()
            }
            Message::McpConnect(id) => self.mcp_action(id, "connect"),
            Message::McpDisconnect(id) => self.mcp_action(id, "disconnect"),
            Message::McpAuthorize(id) => {
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::mcp_authorize(&id) {
                    Ok(url) => {
                        if !url.is_empty() {
                            let _ = open::that(url);
                        }
                        events.push(AppEvent::Toast(
                            "Continue in your browser.".into(),
                            ToastTone::Info,
                        ));
                    }
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::McpLogout(id) => {
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::mcp_logout(&id) {
                    Ok(servers) => events.push(AppEvent::McpLoaded(servers)),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::McpEditorAction(action) => {
                self.mcp_editor.perform(action);
                Task::none()
            }
            Message::McpSave => {
                let raw = self.mcp_editor.text();
                match serde_json::from_str::<Value>(&raw) {
                    Ok(value) => {
                        let events = self.events.clone();
                        std::thread::spawn(move || match daemon::mcp_save(&value) {
                            Ok(servers) => {
                                events.push(AppEvent::McpLoaded(servers));
                                events.push(AppEvent::Toast(
                                    "MCP servers saved.".into(),
                                    ToastTone::Success,
                                ));
                            }
                            Err(error) => {
                                events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                            }
                        });
                    }
                    Err(error) => self.toast(format!("Invalid JSON: {error}"), ToastTone::Danger),
                }
                Task::none()
            }

            Message::ExtensionsRefresh | Message::ReloadExtensions => {
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::reload_extensions(None) {
                    Ok(listing) => events.push(AppEvent::ExtensionsLoaded(Box::new(listing))),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::ToggleExtension(index) => {
                let extension = self.extensions.extensions.get(index);
                if let Some(extension) = extension {
                    let id = extension.id.clone();
                    let enabled = !extension.enabled;
                    let events = self.events.clone();
                    std::thread::spawn(move || match daemon::set_extension_enabled(&id, enabled) {
                        Ok(_) => match daemon::extensions() {
                            Ok(listing) => {
                                events.push(AppEvent::ExtensionsLoaded(Box::new(listing)))
                            }
                            Err(error) => {
                                events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                            }
                        },
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    });
                }
                Task::none()
            }
            Message::TrustExtension(index) => {
                let extension = self.extensions.extensions.get(index);
                if let Some(extension) = extension {
                    let id = extension.id.clone();
                    let events = self.events.clone();
                    std::thread::spawn(move || {
                        match daemon::set_extension_trust(&id, "trusted", Some("trusted")) {
                            Ok(_) => match daemon::extensions() {
                                Ok(listing) => {
                                    events.push(AppEvent::ExtensionsLoaded(Box::new(listing)))
                                }
                                Err(error) => {
                                    events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                                }
                            },
                            Err(error) => {
                                events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                            }
                        }
                    });
                }
                Task::none()
            }
            Message::UntrustExtension(index) => {
                let extension = self.extensions.extensions.get(index);
                if let Some(extension) = extension {
                    let id = extension.id.clone();
                    let events = self.events.clone();
                    std::thread::spawn(move || {
                        match daemon::set_extension_trust(&id, "sandbox", None) {
                            Ok(_) => match daemon::extensions() {
                                Ok(listing) => {
                                    events.push(AppEvent::ExtensionsLoaded(Box::new(listing)))
                                }
                                Err(error) => {
                                    events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                                }
                            },
                            Err(error) => {
                                events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                            }
                        }
                    });
                }
                Task::none()
            }
            Message::RemoveExtension(index) => {
                if let Some(extension) = self.extensions.extensions.get(index) {
                    self.confirm = Some(ConfirmState {
                        title: format!("Remove {}?", extension.name),
                        body:
                            "The extension folder and its data are deleted. This cannot be undone."
                                .into(),
                        confirm: "Remove extension".into(),
                        tone: ToastTone::Danger,
                        action: ConfirmAction::DeleteExtension(index),
                    });
                }
                Task::none()
            }
            Message::RestartDaemon => {
                self.confirm = Some(ConfirmState {
                    title: "Restart the local daemon?".into(),
                    body: "Running turns, terminal commands and deploys stop. The app reconnects automatically."
                        .into(),
                    confirm: "Restart daemon".into(),
                    tone: ToastTone::Warning,
                    action: ConfirmAction::RestartDaemon,
                });
                Task::none()
            }

            Message::DeployProvider(provider) => {
                self.deploy.provider = provider;
                self.deploy.url.clear();
                Task::none()
            }
            Message::DeployTokenChanged(value) => {
                self.deploy.token = value;
                Task::none()
            }
            Message::SaveDeployCredentials => {
                let provider = self.deploy.provider.clone();
                let token = self.deploy.token.clone();
                let events = self.events.clone();
                std::thread::spawn(move || {
                    let fields = json!({"token": token, "accessToken": token});
                    match daemon::set_deploy_credentials(&provider, &fields) {
                        Ok(_) => events.push(AppEvent::Toast(
                            "Deploy credentials saved.".into(),
                            ToastTone::Success,
                        )),
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    }
                });
                Task::none()
            }
            Message::DeployDetect => {
                let path = self.workspace.root.clone();
                if path.is_empty() {
                    self.toast("Open a workspace first.", ToastTone::Warning);
                    return Task::none();
                }
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::detect_deploy(&path) {
                    Ok(detection) => events.push(AppEvent::DeployDetected(Box::new(detection))),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
            Message::DeployStart => self.start_deploy(),
            Message::DeployStop => {
                if let Some(stop) = &self.deploy.stop {
                    stop.store(true, Ordering::Relaxed);
                }
                Task::none()
            }

            Message::Event(event) => {
                self.handle_event(event);
                Task::none()
            }
        }
    }

    // -- boot --------------------------------------------------------------

    fn boot(&mut self, snapshot: Box<DaemonSnapshot>) -> Task<Message> {
        let snapshot = *snapshot;
        self.settings = snapshot.settings.clone().sanitize();
        self.chats = snapshot.chats.sessions.clone();
        self.active_id = snapshot
            .chats
            .active_id
            .clone()
            .filter(|id| self.chats.iter().any(|session| &session.id == id))
            .or_else(|| self.chats.first().map(|session| session.id.clone()));
        self.providers = snapshot.providers.clone();
        self.workspace = snapshot.workspace.clone();
        self.deploy_tools = snapshot.deploy_tools.clone();
        self.platform = snapshot.platform.clone();
        self.shell = snapshot.shell.clone().unwrap_or_default();
        self.os = snapshot.os.clone().unwrap_or_default();
        self.arch = snapshot.arch.clone().unwrap_or(self.arch.clone());
        self.data_dir = snapshot.data_dir.clone();
        self.terminal.cwd = self.workspace.root.clone();
        self.workspace_path = self.workspace.root.clone();
        self.boot = Boot::Ready;
        self.system_prompt_editor =
            text_editor::Content::with_text(&self.settings.system_prompt.clone());

        // Fire the first data loads in parallel.
        let mut tasks = vec![self.refresh_workspace()];
        tasks.push(Task::perform(
            async move { daemon::providers().unwrap_or_default() },
            |providers| Message::Event(AppEvent::ProvidersLoaded(providers)),
        ));
        let provider = self.settings.provider.clone();
        tasks.push(self.load_models(provider));
        tasks.push(Task::perform(
            async move { daemon::mcp_list().unwrap_or_default() },
            |servers| Message::Event(AppEvent::McpLoaded(servers)),
        ));
        tasks.push(Task::perform(
            async move { daemon::skills().unwrap_or_default() },
            |skills| Message::Event(AppEvent::SkillsLoaded(skills)),
        ));
        tasks.push(Task::perform(
            async move { daemon::extensions().unwrap_or_default() },
            |listing| Message::Event(AppEvent::ExtensionsLoaded(Box::new(listing))),
        ));
        Task::batch(tasks)
    }

    fn load_models(&mut self, provider: String) -> Task<Message> {
        Task::perform(
            async move {
                match daemon::models(&provider) {
                    Ok(response) => AppEvent::ModelsLoaded {
                        provider,
                        models: response.models,
                        note: response.note,
                    },
                    Err(error) => {
                        let models = providers::fallback_models(&provider);
                        AppEvent::ModelsLoaded {
                            provider,
                            models,
                            note: format!("Offline catalog · {}", error.message),
                        }
                    }
                }
            },
            Message::Event,
        )
    }

    fn ensure_models_for(&mut self, selection: ProviderSelection) -> Task<Message> {
        let provider = match selection {
            ProviderSelection::Provider => self.settings.provider.clone(),
            ProviderSelection::Session => self
                .active()
                .and_then(|session| session.provider.clone())
                .unwrap_or_else(|| self.settings.provider.clone()),
        };
        if self.models.contains_key(&provider) {
            return Task::none();
        }
        self.load_models(provider)
    }

    fn mcp_action(&mut self, id: String, action: &'static str) -> Task<Message> {
        let events = self.events.clone();
        std::thread::spawn(move || match daemon::mcp_action(&id, action) {
            Ok(servers) => events.push(AppEvent::McpLoaded(servers)),
            Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
        });
        Task::none()
    }

    fn refresh_workspace(&mut self) -> Task<Message> {
        let root = self.workspace.root.clone();
        let events = self.events.clone();
        std::thread::spawn(move || {
            if let Ok(value) = daemon::workspace_tree(&root, 6) {
                let entries = value
                    .get("entries")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                serde_json::from_value::<WorkspaceEntry>(item.clone()).ok()
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let workspace = value
                    .get("workspace")
                    .and_then(|value| serde_json::from_value::<WorkspaceInfo>(value.clone()).ok())
                    .map(Box::new);
                events.push(AppEvent::TreeLoaded { entries, workspace });
            }
            if let Ok(value) = daemon::project_instructions() {
                let file = value
                    .get("file")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let content = value
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !file.is_empty() && !content.trim().is_empty() {
                    events.push(AppEvent::InstructionsLoaded { file, content });
                }
            }
            if let Ok(summary) = daemon::git_summary() {
                events.push(AppEvent::GitLoaded(Box::new(summary)));
            }
        });
        Task::none()
    }

    // -- event handling ----------------------------------------------------

    fn poll(&mut self) -> Task<Message> {
        let events = self.events.drain();
        for event in events {
            self.handle_event(event);
        }
        self.toasts
            .retain(|toast| toast.at.elapsed() < Duration::from_secs(6));
        Task::none()
    }

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Agent(event) => self.handle_agent(event),
            AppEvent::Terminal(event) => self.handle_terminal(event),
            AppEvent::Deploy(event) => self.handle_deploy(event),
            AppEvent::Toast(text, tone) => self.toast(text, tone),
            AppEvent::TitleReady { session_id, title } => {
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    session.title = title;
                    session.title_source = Some("ai".into());
                    self.persist();
                }
                self.title_jobs.remove(&session_id);
            }
            AppEvent::Compacted {
                session_id,
                summary,
                trigger,
                files,
                turns,
                tool_calls,
            } => {
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    let user_turns = session
                        .messages
                        .iter()
                        .enumerate()
                        .filter(|(_, message)| matches!(message, ChatMessage::User { .. }))
                        .map(|(index, _)| index)
                        .collect::<Vec<_>>();
                    let cut = user_turns
                        .get(user_turns.len().saturating_sub(1))
                        .copied()
                        .unwrap_or(0);
                    let recent = session.messages.split_off(cut);
                    let mut message = ChatMessage::assistant(new_id("msg"), now_ms(), 0);
                    if let ChatMessage::Assistant { data } = &mut message {
                        data.content = summary;
                        data.compaction = Some(crate::model::types::CompactionMeta {
                            files,
                            turns,
                            tool_calls,
                            at: now_ms(),
                            trigger,
                            fallback: false,
                        });
                    }
                    session.messages = vec![message];
                    session.messages.extend(recent);
                    self.persist();
                }
                let pending = self.pending_run.take();
                if let Some(session_id) = pending {
                    if self.active_id.as_deref() == Some(session_id.as_str()) {
                        self.start_run(session_id);
                    }
                }
            }
            AppEvent::WorkspaceRefreshed(workspace) => {
                self.workspace = *workspace;
                self.workspace_path = self.workspace.root.clone();
                self.terminal.cwd = self.workspace.root.clone();
                let _ = self.refresh_workspace();
            }
            AppEvent::ModelsLoaded {
                provider,
                models,
                note,
            } => {
                if models.is_empty() {
                    self.models
                        .insert(provider.clone(), providers::fallback_models(&provider));
                } else {
                    self.models.insert(provider.clone(), models);
                }
                self.model_note.insert(provider.clone(), note);
                if provider == self.settings.provider && self.settings.model.is_empty() {
                    if let Some(first) = self.models.get(&provider).and_then(|list| list.first()) {
                        self.settings.model = first.id.clone();
                    }
                }
            }
            AppEvent::ProvidersLoaded(providers) => {
                self.providers = providers;
            }
            AppEvent::SettingsSaved(settings) => {
                self.settings = (*settings).sanitize();
            }
            AppEvent::ChatsSaved(result) => {
                if let Err(error) = result {
                    self.toast(error, ToastTone::Danger);
                }
            }
            AppEvent::FileLoaded(file) => {
                let content = file.content.clone();
                self.preview.file = Some(*file);
                self.preview.editor = text_editor::Content::with_text(&content);
                self.preview.dirty = false;
                self.preview.loading = false;
                self.preview.error.clear();
            }
            AppEvent::TreeLoaded { entries, workspace } => {
                self.tree = entries;
                if let Some(workspace) = workspace {
                    if workspace.root != self.workspace.root {
                        self.workspace = *workspace;
                    }
                }
            }
            AppEvent::GitLoaded(summary) => {
                self.git = *summary;
            }
            AppEvent::McpLoaded(servers) => {
                self.mcp = servers;
            }
            AppEvent::SkillsLoaded(skills) => {
                self.skills = skills;
            }
            AppEvent::ExtensionsLoaded(listing) => {
                self.extensions = *listing;
            }
            AppEvent::DeployDetected(detection) => {
                self.deploy.detection = Some(*detection);
                self.deploy_detected = true;
            }
            AppEvent::InstructionsLoaded { file, content } => {
                self.project_instructions = Some((file, content));
            }
        }
    }

    fn handle_agent(&mut self, event: AgentEvent) {
        match event {
            AgentEvent::RoundStarted { session_id, round } => {
                let _ = (session_id, round);
            }
            AgentEvent::AssistantStarted {
                session_id,
                message_id,
                round,
            } => {
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    if !session
                        .messages
                        .iter()
                        .any(|message| message.id() == message_id)
                    {
                        session.messages.push(ChatMessage::assistant(
                            message_id.clone(),
                            now_ms(),
                            round,
                        ));
                    }
                }
                self.scroll_to_bottom = true;
            }
            AgentEvent::AssistantText {
                session_id,
                message_id,
                delta,
            } => {
                if let Some(message) = self.find_message_mut(&session_id, &message_id) {
                    if let Some(data) = message.assistant_mut() {
                        data.content.push_str(&delta);
                    }
                }
                self.scroll_to_bottom = true;
            }
            AgentEvent::AssistantReasoning {
                session_id,
                message_id,
                delta,
            } => {
                if let Some(message) = self.find_message_mut(&session_id, &message_id) {
                    if let Some(data) = message.assistant_mut() {
                        data.reasoning.push_str(&delta);
                    }
                }
            }
            AgentEvent::AssistantUsage {
                session_id,
                message_id,
                usage,
            } => {
                if let Some(message) = self.find_message_mut(&session_id, &message_id) {
                    if let Some(data) = message.assistant_mut() {
                        data.usage = Some(usage);
                    }
                }
            }
            AgentEvent::AssistantComplete {
                session_id,
                message,
            } => {
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    if let Some(existing) = session
                        .messages
                        .iter_mut()
                        .find(|entry| entry.id() == message.id)
                    {
                        *existing = ChatMessage::Assistant { data: message };
                    } else {
                        session
                            .messages
                            .push(ChatMessage::Assistant { data: message });
                    }
                    session.updated_at = now_ms();
                }
                self.scroll_to_bottom = true;
            }
            AgentEvent::ToolAdded {
                session_id,
                message,
            } => {
                let waiting_question = message.status == ToolRunStatus::Awaiting
                    && message.call.name == "ask_question";
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    if !session
                        .messages
                        .iter()
                        .any(|entry| entry.id() == message.id)
                    {
                        if waiting_question {
                            self.question = QuestionState::from_call(&message.call);
                        }
                        session.messages.push(ChatMessage::Tool {
                            data: message.clone(),
                        });
                    }
                }
                self.scroll_to_bottom = true;
            }
            AgentEvent::ToolUpdated {
                session_id,
                message,
            } => {
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    if let Some(existing) = session
                        .messages
                        .iter_mut()
                        .find(|entry| entry.id() == message.id)
                    {
                        *existing = ChatMessage::Tool {
                            data: message.clone(),
                        };
                    } else {
                        session.messages.push(ChatMessage::Tool {
                            data: message.clone(),
                        });
                    }
                }
                if message.status != ToolRunStatus::Awaiting {
                    if self
                        .question
                        .as_ref()
                        .map(|state| state.call_id == message.call.id)
                        .unwrap_or(false)
                    {
                        self.question = None;
                    }
                }
            }
            AgentEvent::Todos { session_id, items } => {
                if self.active_id.as_deref() == Some(session_id.as_str()) {
                    self.todos = items;
                }
            }
            AgentEvent::TurnFinished {
                session_id,
                stopped,
                error,
            } => {
                let was_running = self
                    .running
                    .as_ref()
                    .map(|run| run.session_id == session_id)
                    .unwrap_or(false);
                if was_running {
                    self.running = None;
                }
                if let Some(problem) = error {
                    self.toast(problem, ToastTone::Danger);
                } else if stopped {
                    self.toast("Stopped.", ToastTone::Info);
                }
                self.persist();
                if let Some(session) = self
                    .chats
                    .iter_mut()
                    .find(|session| session.id == session_id)
                {
                    session.updated_at = now_ms();
                    if self.settings.ai_session_titles
                        && session.title_source.as_deref() == Some("fallback")
                        && !self.title_jobs.contains(&session_id)
                    {
                        let first_user = session.messages.iter().find_map(|message| {
                            message.user_ref().map(|data| data.content.clone())
                        });
                        let first_answer = session.messages.iter().rev().find_map(|message| {
                            message.assistant_ref().map(|data| data.content.clone())
                        });
                        if let (Some(user), Some(answer)) = (first_user, first_answer) {
                            if !user.trim().is_empty() && !answer.trim().is_empty() {
                                self.title_jobs.insert(session_id.clone());
                                let settings = self.settings.clone();
                                let model = self.model_info(&settings.provider, &settings.model);
                                let events = self.events.clone();
                                let id = session_id.clone();
                                std::thread::spawn(move || {
                                    if let Ok(title) = agent::generate_title(
                                        &settings,
                                        model.as_ref(),
                                        &user,
                                        &answer,
                                    ) {
                                        events.push(AppEvent::TitleReady {
                                            session_id: id,
                                            title,
                                        });
                                    }
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    fn find_message_mut(&mut self, session_id: &str, message_id: &str) -> Option<&mut ChatMessage> {
        self.chats
            .iter_mut()
            .find(|session| session.id == session_id)
            .and_then(|session| {
                session
                    .messages
                    .iter_mut()
                    .find(|message| message.id() == message_id)
            })
    }

    fn handle_terminal(&mut self, event: TerminalEvent) {
        match event {
            TerminalEvent::Out(text) => {
                let lines = crate::model::ansi::parse(&text);
                self.terminal.output.extend(lines);
                if self.terminal.output.len() > 4000 {
                    self.terminal
                        .output
                        .drain(..self.terminal.output.len() - 4000);
                }
            }
            TerminalEvent::Exit { code, cwd, .. } => {
                self.terminal.running = None;
                self.terminal.cwd = cwd;
                self.terminal.exit = Some((code, String::new()));
            }
            TerminalEvent::Error(message) => {
                self.terminal.running = None;
                self.toast(message, ToastTone::Danger);
            }
        }
    }

    fn handle_deploy(&mut self, event: DeployEvent) {
        match event {
            DeployEvent::Start { provider, path } => {
                self.deploy
                    .logs
                    .push(("meta".into(), format!("Deploying {path} to {provider}")));
            }
            DeployEvent::Step { label, .. } => {
                self.deploy.logs.push(("meta".into(), format!("— {label}")));
            }
            DeployEvent::Log { stream, text } => {
                self.deploy.logs.push((stream, text));
            }
            DeployEvent::Done { url, .. } => {
                self.deploy.running = false;
                self.deploy.stop = None;
                self.deploy.url = url;
                self.toast("Deployed.", ToastTone::Success);
            }
            DeployEvent::Error { message } => {
                self.deploy.running = false;
                self.deploy.stop = None;
                self.deploy.error = message.clone();
                self.toast(message, ToastTone::Danger);
            }
            DeployEvent::Raw(_) => {}
        }
    }

    // -- sending -----------------------------------------------------------

    fn send(&mut self) -> Task<Message> {
        let text = self.composer.text();
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() && self.attachments.is_empty() {
            return Task::none();
        }
        if self.running.is_some() {
            self.toast(
                "Wait for the current answer to finish, or stop it.",
                ToastTone::Warning,
            );
            return Task::none();
        }
        if trimmed.starts_with('/') {
            return self.command(&trimmed);
        }

        self.composer = text_editor::Content::with_text("");
        self.composer_empty = true;

        if self.active_id.is_none() {
            self.new_chat();
        }
        let attachments = std::mem::take(&mut self.attachments);
        let title = crate::model::types::title_from_text(&trimmed);
        let now = now_ms();
        let provider = self.settings.provider.clone();
        let model = self.settings.model.clone();
        let mode = self.settings.mode;
        let workspace = self.workspace.root.clone();
        let session_id = match self.active_mut() {
            Some(session) => {
                let mut message = ChatMessage::user(trimmed.clone(), now);
                if let ChatMessage::User { data } = &mut message {
                    data.attachments = if attachments.is_empty() {
                        None
                    } else {
                        Some(attachments)
                    };
                }
                session.messages.push(message);
                session.updated_at = now;
                session.provider = Some(provider);
                session.model = Some(model);
                session.mode = Some(mode);
                session.workspace = Some(workspace);
                if session.title.trim().is_empty() || session.title == "New conversation" {
                    session.title = title;
                    session.title_source = Some("fallback".into());
                }
                session.id.clone()
            }
            None => return Task::none(),
        };

        if conversation::should_auto_compact(
            &self
                .active()
                .map(|session| session.messages.clone())
                .unwrap_or_default(),
            self.active_model(),
        ) {
            self.pending_run = Some(session_id.clone());
            self.spawn_compaction(session_id, String::new(), "auto");
            self.toast("Compacting the context before sending…", ToastTone::Info);
        } else {
            self.start_run(session_id);
        }
        self.persist();
        Task::none()
    }

    fn command(&mut self, text: &str) -> Task<Message> {
        let mut parts = text.splitn(2, char::is_whitespace);
        let name = parts.next().unwrap_or("").to_lowercase();
        let rest = parts.next().unwrap_or("").trim().to_string();
        match name.as_str() {
            "/new" => {
                self.composer = text_editor::Content::with_text("");
                self.new_chat();
            }
            "/clear" => {
                self.composer = text_editor::Content::with_text("");
                self.confirm = Some(ConfirmState {
                    title: "Clear this conversation?".into(),
                    body: "The messages in this conversation will be removed from your local history. Workspace files are not touched."
                        .into(),
                    confirm: "Clear conversation".into(),
                    tone: ToastTone::Danger,
                    action: ConfirmAction::ClearChat,
                });
            }
            "/compact" => {
                self.composer = text_editor::Content::with_text("");
                if let Some(session) = self.active() {
                    if session.messages.len() < 4 {
                        self.toast(
                            "There is not enough conversation to compact yet.",
                            ToastTone::Info,
                        );
                    } else if self.running.is_some() {
                        self.toast(
                            "Wait for the current answer to finish, then run /compact.",
                            ToastTone::Info,
                        );
                    } else {
                        let id = session.id.clone();
                        self.spawn_compaction(id, rest, "manual");
                    }
                }
            }
            "/settings" => {
                self.composer = text_editor::Content::with_text("");
                self.modal = Some(Modal::Settings);
            }
            "/terminal" => {
                self.composer = text_editor::Content::with_text("");
                self.terminal.open = true;
            }
            "/help" => {
                self.composer = text_editor::Content::with_text("");
                self.toast(
                    "Commands: /new, /clear, /compact [focus], /settings, /terminal, /help",
                    ToastTone::Info,
                );
            }
            _ => {
                self.toast(
                    format!("Unknown command {name}. Try /help."),
                    ToastTone::Warning,
                );
            }
        }
        Task::none()
    }

    fn start_run(&mut self, session_id: String) {
        if self.running.is_some() {
            return;
        }
        let Some(session) = self.chats.iter().find(|session| session.id == session_id) else {
            return;
        };
        if self.settings.model.trim().is_empty() {
            self.toast(
                "Choose a model before sending a message.",
                ToastTone::Warning,
            );
            return;
        }
        let model = self.model_info(&self.settings.provider, &self.settings.model);
        let history = session.messages.clone();
        let mut system = prompt::system_for_session(
            &self.settings,
            &prompt::Environment {
                platform: self.platform.clone(),
                os: self.os.clone(),
                arch: self.arch.clone(),
                shell: self.shell.clone(),
                root: self.workspace.root.clone(),
            },
            self.workspace.name.as_str(),
            self.project_instructions
                .as_ref()
                .map(|(file, content)| (file.as_str(), content.as_str())),
            session.system_prompt.as_deref(),
        );
        if !self.skills.is_empty() {
            let enabled: Vec<String> = self
                .skills
                .iter()
                .filter(|skill| skill.enabled)
                .map(|skill| format!("- {} — {}", skill.name, skill.description))
                .collect();
            if !enabled.is_empty() {
                system.push_str("\n# Installed skills\nLoad a skill with the `skill` tool before using it. Available:\n");
                system.push_str(&enabled.join("\n"));
                system.push('\n');
            }
        }
        if !self.todos.is_empty() {
            system.push_str("\n# Current todo list\n");
            for item in &self.todos {
                system.push_str(&format!("{} {}\n", item.status.symbol(), item.content));
            }
        }

        let stop = Arc::new(AtomicBool::new(false));
        let approval = Arc::new(Mutex::new(None));
        let question = Arc::new(Mutex::new(None));
        let bridge = Bridge {
            events: self.events.clone(),
            stop: stop.clone(),
            approval: approval.clone(),
            question: question.clone(),
        };
        let request = TurnRequest {
            session_id: session_id.clone(),
            settings: self.settings.clone(),
            model,
            system,
            history,
            mcp_servers: self.mcp.clone(),
            extra_tools: Vec::new(),
        };
        self.running = Some(Run {
            session_id: session_id.clone(),
            stop,
            approval,
            question,
            started: Instant::now(),
        });
        std::thread::spawn(move || agent::run_turn(request, &bridge));
    }

    fn spawn_compaction(&mut self, session_id: String, focus: String, trigger: &str) {
        let Some(session) = self.chats.iter().find(|session| session.id == session_id) else {
            return;
        };
        let messages = session.messages.clone();
        let user_turns = messages
            .iter()
            .enumerate()
            .filter(|(_, message)| matches!(message, ChatMessage::User { .. }))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let cut = user_turns
            .get(user_turns.len().saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let older = &messages[..cut];
        if older.is_empty() {
            self.toast(
                "There is not enough conversation to compact yet.",
                ToastTone::Info,
            );
            return;
        }
        let transcript = agent::transcript(older);
        let files = written_files(older);
        let turns = older
            .iter()
            .filter(|message| matches!(message, ChatMessage::User { .. }))
            .count() as u32;
        let tool_calls = older
            .iter()
            .filter(|message| matches!(message, ChatMessage::Tool { .. }))
            .count() as u32;
        let settings = self.settings.clone();
        let model = self.model_info(&settings.provider, &settings.model);
        let events = self.events.clone();
        let trigger = trigger.to_string();
        std::thread::spawn(move || {
            match agent::compact_transcript(&settings, model.as_ref(), &transcript, "", &focus) {
                Ok(summary) => events.push(AppEvent::Compacted {
                    session_id,
                    summary,
                    trigger,
                    files,
                    turns,
                    tool_calls,
                }),
                Err(error) => events.push(AppEvent::Toast(error, ToastTone::Danger)),
            }
        });
    }

    // -- chat management ---------------------------------------------------

    pub fn new_chat(&mut self) {
        let session = ChatSession {
            id: new_id("chat"),
            title: "New conversation".into(),
            created_at: now_ms(),
            updated_at: now_ms(),
            messages: Vec::new(),
            provider: Some(self.settings.provider.clone()),
            model: Some(self.settings.model.clone()),
            mode: Some(self.settings.mode),
            workspace: Some(self.workspace.root.clone()),
            title_source: Some("fallback".into()),
            system_prompt: None,
        };
        self.active_id = Some(session.id.clone());
        self.chats.insert(0, session);
        self.view = ChatViewMode::Chat;
        self.todos.clear();
        self.persist();
    }

    fn run_confirm(&mut self, action: ConfirmAction) -> Task<Message> {
        match action {
            ConfirmAction::ClearChat => {
                if let Some(session) = self.active_mut() {
                    session.messages.clear();
                    session.title = "New conversation".into();
                    session.title_source = Some("fallback".into());
                }
                self.todos.clear();
                self.persist();
                Task::none()
            }
            ConfirmAction::DeleteChat(index) => {
                if index < self.chats.len() {
                    let session = self.chats.remove(index);
                    if self.active_id.as_deref() == Some(session.id.as_str()) {
                        self.active_id = self.chats.first().map(|session| session.id.clone());
                    }
                    self.persist();
                }
                Task::none()
            }
            ConfirmAction::ResetChats => {
                self.chats.clear();
                self.active_id = None;
                self.persist();
                self.toast("Conversations reset.", ToastTone::Success);
                Task::none()
            }
            ConfirmAction::ResetSettings => {
                self.settings = AppSettings::default();
                self.system_prompt_editor =
                    text_editor::Content::with_text(&self.settings.system_prompt);
                self.save_setting(serde_json::to_value(&self.settings).unwrap_or(Value::Null));
                self.toast("Settings reset.", ToastTone::Success);
                Task::none()
            }
            ConfirmAction::RemoveWorkspace(index) => {
                if let Some(path) = self
                    .workspace
                    .workspaces
                    .get(index)
                    .map(|entry| entry.path.clone())
                {
                    let events = self.events.clone();
                    std::thread::spawn(move || match daemon::remove_workspace(&path) {
                        Ok(workspace) => {
                            events.push(AppEvent::WorkspaceRefreshed(Box::new(workspace)))
                        }
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    });
                }
                Task::none()
            }
            ConfirmAction::DeleteExtension(index) => {
                if let Some(extension) = self.extensions.extensions.get(index) {
                    let id = extension.id.clone();
                    let events = self.events.clone();
                    std::thread::spawn(move || match daemon::remove_extension(&id, true) {
                        Ok(_) => match daemon::extensions() {
                            Ok(listing) => {
                                events.push(AppEvent::ExtensionsLoaded(Box::new(listing)))
                            }
                            Err(error) => {
                                events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                            }
                        },
                        Err(error) => {
                            events.push(AppEvent::Toast(error.message, ToastTone::Danger))
                        }
                    });
                }
                Task::none()
            }
            ConfirmAction::RestartDaemon => {
                let events = self.events.clone();
                std::thread::spawn(move || match daemon::restart_daemon() {
                    Ok(_) => events.push(AppEvent::Toast(
                        "Daemon restarting. It will reconnect shortly.".into(),
                        ToastTone::Info,
                    )),
                    Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
                });
                Task::none()
            }
        }
    }

    // -- terminal and deploy ----------------------------------------------

    fn run_terminal(&mut self, explicit: Option<String>) -> Task<Message> {
        if self.terminal.running.is_some() {
            self.toast("A terminal command is already running.", ToastTone::Warning);
            return Task::none();
        }
        let clear_input = explicit.is_none();
        let command = explicit.unwrap_or_else(|| self.terminal.input.trim().to_string());
        if command.is_empty() {
            return Task::none();
        }
        if clear_input {
            self.terminal.input.clear();
        }
        self.terminal.output.push(crate::model::ansi::AnsiLine {
            spans: vec![crate::model::ansi::AnsiSpan {
                text: format!("$ {command}"),
                style: crate::model::ansi::AnsiStyle {
                    bold: true,
                    ..Default::default()
                },
            }],
        });
        let stop = Arc::new(AtomicBool::new(false));
        self.terminal.running = Some(stop.clone());
        self.terminal.exit = None;
        self.terminal.open = true;
        let cwd = if self.terminal.cwd.is_empty() {
            self.workspace.root.clone()
        } else {
            self.terminal.cwd.clone()
        };
        let events = self.events.clone();
        std::thread::spawn(move || {
            let _ = daemon::stream_terminal(&command, &cwd, stop.as_ref(), &mut |event| {
                events.push(AppEvent::Terminal(event));
            });
        });
        Task::none()
    }

    fn start_deploy(&mut self) -> Task<Message> {
        if self.workspace.root.is_empty() {
            self.toast("Open a workspace first.", ToastTone::Warning);
            return Task::none();
        }
        let body = json!({
            "provider": self.deploy.provider,
            "path": self.workspace.root,
            "detection": self.deploy.detection,
            "options": {}
        });
        let stop = Arc::new(AtomicBool::new(false));
        self.deploy.stop = Some(stop.clone());
        self.deploy.running = true;
        self.deploy.url.clear();
        self.deploy.error.clear();
        self.deploy.logs.clear();
        let events = self.events.clone();
        std::thread::spawn(move || {
            let _ = daemon::stream_deploy(&body, stop.as_ref(), &mut |event| {
                events.push(AppEvent::Deploy(event));
            });
        });
        Task::none()
    }

    // -- helpers -----------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>, tone: ToastTone) {
        self.toast_seq += 1;
        self.toasts.push(Toast {
            id: self.toast_seq,
            text: text.into(),
            tone,
            at: Instant::now(),
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    fn persist(&mut self) {
        let sessions = self.chats.clone();
        let active = self.active_id.clone();
        std::thread::spawn(move || {
            let _ = daemon::save_chats(&sessions, active.as_deref());
        });
    }

    fn save_setting(&mut self, patch: Value) {
        let events = self.events.clone();
        std::thread::spawn(move || match daemon::patch_settings(&patch) {
            Ok(response) => events.push(AppEvent::SettingsSaved(Box::new(response.settings))),
            Err(error) => events.push(AppEvent::Toast(error.message, ToastTone::Danger)),
        });
    }

    fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        match shortcut {
            Shortcut::Escape => {
                if self.confirm.is_some() {
                    self.confirm = None;
                } else if self.palette.is_some() {
                    self.palette = None;
                } else if self.question.is_some() {
                    self.question = None;
                    if let Some(run) = &self.running {
                        run.resolve_question(AskResult {
                            dismissed: true,
                            answers: Vec::new(),
                        });
                    }
                } else if self.modal.is_some() {
                    self.modal = None;
                }
                Task::none()
            }
            Shortcut::Palette => {
                self.palette = Some(Palette {
                    query: String::new(),
                    index: 0,
                });
                Task::none()
            }
            Shortcut::NewChat => {
                self.new_chat();
                Task::none()
            }
            Shortcut::Settings => {
                self.modal = Some(Modal::Settings);
                Task::none()
            }
            Shortcut::Terminal => {
                self.terminal.open = !self.terminal.open;
                Task::none()
            }
            Shortcut::Send => self.send(),
            Shortcut::Stop => self.update(Message::Stop),
            Shortcut::ToggleSidebar => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                Task::none()
            }
            Shortcut::Compact => self.update(Message::Send),
        }
    }

    pub fn palette_matches(&self) -> Vec<(&'static str, PaletteAction)> {
        let needle = self
            .palette
            .as_ref()
            .map(|palette| palette.query.to_lowercase())
            .unwrap_or_default();
        PaletteAction::ALL
            .iter()
            .copied()
            .filter(|action| needle.is_empty() || action.label().to_lowercase().contains(&needle))
            .map(|action| (action.label(), action))
            .collect()
    }

    fn run_palette(&mut self, action: PaletteAction) -> Task<Message> {
        match action {
            PaletteAction::NewChat => {
                self.new_chat();
                Task::none()
            }
            PaletteAction::Settings => {
                self.modal = Some(Modal::Settings);
                Task::none()
            }
            PaletteAction::Workspace => {
                self.modal = Some(Modal::Workspace);
                Task::none()
            }
            PaletteAction::Mcp => {
                self.modal = Some(Modal::Mcp);
                Task::none()
            }
            PaletteAction::Extensions => {
                self.modal = Some(Modal::Extensions);
                Task::none()
            }
            PaletteAction::Deploy => {
                self.modal = Some(Modal::Deploy);
                Task::none()
            }
            PaletteAction::Terminal => {
                self.terminal.open = !self.terminal.open;
                Task::none()
            }
            PaletteAction::ToggleTheme => {
                let dark = crate::ui::theme::is_dark(self);
                let next = if dark { "light" } else { "dark" };
                self.settings.theme = next.into();
                self.save_setting(json!({"theme": next}));
                Task::none()
            }
            PaletteAction::ToggleTrajectory => {
                self.view = match self.view {
                    ChatViewMode::Chat => ChatViewMode::Trajectory,
                    ChatViewMode::Trajectory => ChatViewMode::Chat,
                };
                Task::none()
            }
            PaletteAction::Compact => {
                if let Some(session) = self.active() {
                    let id = session.id.clone();
                    self.spawn_compaction(id, String::new(), "manual");
                }
                Task::none()
            }
            PaletteAction::Clear => {
                self.confirm = Some(ConfirmState {
                    title: "Clear this conversation?".into(),
                    body: "The messages in this conversation will be removed from your local history. Workspace files are not touched."
                        .into(),
                    confirm: "Clear conversation".into(),
                    tone: ToastTone::Danger,
                    action: ConfirmAction::ClearChat,
                });
                Task::none()
            }
            PaletteAction::Stop => self.update(Message::Stop),
            PaletteAction::ToggleSidebar => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                Task::none()
            }
            PaletteAction::ResetChats => {
                self.confirm = Some(ConfirmState {
                    title: "Reset all conversations?".into(),
                    body: "Every conversation in your local history will be removed. Workspace files and settings are kept."
                        .into(),
                    confirm: "Reset conversations".into(),
                    tone: ToastTone::Danger,
                    action: ConfirmAction::ResetChats,
                });
                Task::none()
            }
        }
    }

    fn attach_path(&mut self, path: PathBuf) -> Task<Message> {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("attachment")
            .to_string();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mime = match extension.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            _ => "",
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast("That file could not be read.", ToastTone::Danger);
            return Task::none();
        };
        if bytes.len() > 4 * 1024 * 1024 {
            self.toast("Attachments are limited to 4 MB.", ToastTone::Warning);
            return Task::none();
        }
        let (kind, data_url, text) = if mime.is_empty() {
            match String::from_utf8(bytes.clone()) {
                Ok(text) => (AttachmentKind::Text, None, Some(text)),
                Err(_) => {
                    self.toast("That file is binary and not an image.", ToastTone::Warning);
                    return Task::none();
                }
            }
        } else {
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            (
                AttachmentKind::Image,
                Some(format!("data:{mime};base64,{encoded}")),
                None,
            )
        };
        self.attachments.push(Attachment {
            id: new_id("att"),
            name,
            kind,
            mime: mime.to_string(),
            data_url,
            text,
            size: std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
        });
        self.toast("Attached.", ToastTone::Success);
        Task::none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderSelection {
    Provider,
    Session,
}

fn written_files(messages: &[ChatMessage]) -> Vec<String> {
    let mut files = Vec::new();
    for message in messages {
        if let ChatMessage::Tool { data } = message {
            if matches!(
                data.call.name.as_str(),
                "write_file" | "edit_file" | "rewrite_file"
            ) {
                if let Some(path) = data.call.arg_str("path") {
                    if !files.iter().any(|entry| entry == path) {
                        files.push(path.to_string());
                    }
                }
            }
        }
    }
    files
}

/// Convenience used by the UI for the active turn's streamed text.
pub fn assistant_streaming(app: &App, message_id: &str) -> bool {
    app.running
        .as_ref()
        .map(|run| run.session_id.as_str())
        .and_then(|id| app.chats.iter().find(|session| session.id == id))
        .and_then(|session| {
            session
                .messages
                .iter()
                .find(|message| message.id() == message_id)
        })
        .map(|message| matches!(message, ChatMessage::Assistant { .. }))
        .unwrap_or(false)
}

pub fn usage_total(messages: &[ChatMessage]) -> Usage {
    let mut usage = Usage::default();
    for message in messages {
        if let Some(data) = message.assistant_ref() {
            if let Some(value) = &data.usage {
                usage.input = Some(usage.input.unwrap_or(0) + value.input.unwrap_or(0));
                usage.output = Some(usage.output.unwrap_or(0) + value.output.unwrap_or(0));
            }
            if let Some(cost) = data.cost {
                usage.cost = Some(usage.cost.unwrap_or(0.0) + cost);
            }
        }
    }
    usage
}
