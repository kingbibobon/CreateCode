//! Provider catalogue, reasoning controls, themes and permission modes.
//! Pure data and small helpers; the UI and the agent both read from here.

use crate::model::types::{
    AppSettings, ModelInfo, Pricing, ProviderCredentials, ReasoningOption, ToolSetting,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderDef {
    pub id: &'static str,
    pub name: &'static str,
    pub format: &'static str,
    pub base_url: &'static str,
    pub keyless: bool,
    pub key_hint: &'static str,
    pub note: &'static str,
}

pub const PROVIDERS: &[ProviderDef] = &[
    ProviderDef {
        id: "openai",
        name: "OpenAI",
        format: "openai",
        base_url: "https://api.openai.com/v1",
        keyless: false,
        key_hint: "sk-…",
        note: "GPT and Codex models. Requests are made by your local daemon, never by Bibobonking.",
    },
    ProviderDef {
        id: "anthropic",
        name: "Anthropic",
        format: "anthropic",
        base_url: "https://api.anthropic.com/v1",
        keyless: false,
        key_hint: "sk-ant-…",
        note: "Claude models, including extended thinking where the model supports it.",
    },
    ProviderDef {
        id: "google",
        name: "Google",
        format: "gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        keyless: false,
        key_hint: "AIza…",
        note: "Gemini models through the Generative Language API.",
    },
    ProviderDef {
        id: "opencode",
        name: "OpenCode",
        format: "openai",
        base_url: "https://opencode.ai/inference/v1",
        keyless: false,
        key_hint: "OpenCode API key",
        note: "OpenCode routes each model to its native API. Free-tier models only work inside OpenCode and are hidden.",
    },
    ProviderDef {
        id: "deepseek",
        name: "DeepSeek",
        format: "openai",
        base_url: "https://api.deepseek.com",
        keyless: false,
        key_hint: "sk-…",
        note: "DeepSeek chat and reasoning models.",
    },
    ProviderDef {
        id: "openrouter",
        name: "OpenRouter",
        format: "openai",
        base_url: "https://openrouter.ai/api/v1",
        keyless: false,
        key_hint: "sk-or-…",
        note: "One key for hundreds of models and providers.",
    },
    ProviderDef {
        id: "groq",
        name: "Groq",
        format: "openai",
        base_url: "https://api.groq.com/openai/v1",
        keyless: false,
        key_hint: "gsk_…",
        note: "",
    },
    ProviderDef {
        id: "mistral",
        name: "Mistral",
        format: "openai",
        base_url: "https://api.mistral.ai/v1",
        keyless: false,
        key_hint: "…",
        note: "",
    },
    ProviderDef {
        id: "xai",
        name: "xAI",
        format: "openai",
        base_url: "https://api.x.ai/v1",
        keyless: false,
        key_hint: "xai-…",
        note: "",
    },
    ProviderDef {
        id: "together",
        name: "Together AI",
        format: "openai",
        base_url: "https://api.together.xyz/v1",
        keyless: false,
        key_hint: "…",
        note: "",
    },
    ProviderDef {
        id: "ollama",
        name: "Ollama",
        format: "openai",
        base_url: "http://localhost:11434/v1",
        keyless: true,
        key_hint: "Not required",
        note: "Runs on your machine. The daemon reaches it at localhost; no data leaves your computer.",
    },
    ProviderDef {
        id: "custom",
        name: "Custom endpoint",
        format: "openai",
        base_url: "",
        keyless: false,
        key_hint: "Optional",
        note: "Any OpenAI-compatible endpoint or proxy you control.",
    },
];

pub fn provider(id: &str) -> Option<&'static ProviderDef> {
    PROVIDERS.iter().find(|entry| entry.id == id)
}

pub fn provider_exists(id: &str) -> bool {
    provider(id).is_some()
}

pub fn provider_name(id: &str) -> &str {
    provider(id).map(|entry| entry.name).unwrap_or(id)
}

pub fn has_credentials(settings: &AppSettings) -> bool {
    let Some(def) = provider(&settings.provider) else {
        return false;
    };
    if def.keyless {
        return true;
    }
    if settings.provider == "custom" {
        return settings
            .providers
            .get("custom")
            .and_then(|entry| entry.base_url.as_deref())
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
    }
    // The real key lives in the daemon; the UI uses the provider status list.
    // This fallback only drives sending when the snapshot has not arrived.
    true
}

pub fn base_url(settings: &AppSettings, id: &str) -> String {
    settings
        .providers
        .get(id)
        .and_then(|entry: &ProviderCredentials| entry.base_url.clone())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            provider(id)
                .map(|entry| entry.base_url.to_string())
                .unwrap_or_default()
        })
}

pub const EFFORT_ORDER: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];

pub fn effort_label(effort: &str) -> &'static str {
    match effort {
        "none" => "None",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra high",
        "max" => "Max",
        _ => "Medium",
    }
}

pub fn effort_description(effort: &str) -> &'static str {
    match effort {
        "none" => "Disable extra reasoning",
        "minimal" => "Very light reasoning",
        "low" => "Fast, lighter reasoning",
        "medium" => "Balanced reasoning",
        "high" => "Deeper reasoning, slower",
        "xhigh" => "Very deep reasoning",
        "max" => "Maximum effort the model allows",
        _ => "Balanced reasoning",
    }
}

pub fn effort_values(model: Option<&ModelInfo>) -> Vec<String> {
    for option in model.map(|m| m.reasoning_options.as_slice()).unwrap_or(&[]) {
        if let ReasoningOption::Effort { values } = option {
            return values.clone();
        }
    }
    Vec::new()
}

pub fn effort_options(model: Option<&ModelInfo>) -> Vec<String> {
    let mut values = effort_values(model);
    values.sort_by_key(|value| {
        EFFORT_ORDER
            .iter()
            .position(|entry| entry == value)
            .unwrap_or(usize::MAX)
    });
    values
}

pub fn has_budget(model: Option<&ModelInfo>) -> bool {
    model
        .map(|m| {
            m.reasoning_options
                .iter()
                .any(|o| matches!(o, ReasoningOption::BudgetTokens { .. }))
        })
        .unwrap_or(false)
}

pub fn has_toggle(model: Option<&ModelInfo>) -> bool {
    model
        .map(|m| {
            m.reasoning_options
                .iter()
                .any(|o| matches!(o, ReasoningOption::Toggle))
        })
        .unwrap_or(false)
}

pub fn supports_reasoning_control(model: Option<&ModelInfo>) -> bool {
    !effort_values(model).is_empty() || has_budget(model)
}

pub fn supports_reasoning(model: Option<&ModelInfo>) -> bool {
    supports_reasoning_control(model) || has_toggle(model)
}

pub fn default_effort(model: Option<&ModelInfo>) -> String {
    let values = effort_values(model);
    if values.is_empty() {
        return "medium".into();
    }
    for candidate in ["medium", "high", "low"] {
        if values.iter().any(|value| value == candidate) {
            return candidate.into();
        }
    }
    values[0].clone()
}

pub fn normalize_effort(effort: &str, model: Option<&ModelInfo>) -> String {
    let values = effort_values(model);
    if values.is_empty() {
        return effort.to_string();
    }
    if values.iter().any(|value| value == effort) {
        return effort.to_string();
    }
    default_effort(model)
}

pub fn budget_bounds(model: Option<&ModelInfo>) -> (u64, u64) {
    if let Some(m) = model {
        for option in &m.reasoning_options {
            if let ReasoningOption::BudgetTokens { min, max } = option {
                let low = min.unwrap_or(1024).max(0);
                let high = max.unwrap_or(32_768).max(low);
                return (low, high);
            }
        }
    }
    (1024, 32_768)
}

pub fn budget_for_effort(effort: &str, model: Option<&ModelInfo>) -> u64 {
    let base = match effort {
        "none" | "minimal" => 1024,
        "low" => 2048,
        "medium" => 8192,
        "high" => 16_384,
        "xhigh" => 24_576,
        "max" => 32_768,
        _ => 8192,
    };
    let (min, max) = budget_bounds(model);
    base.max(min).min(max)
}

// ---------------------------------------------------------------------------
// Model metadata
// ---------------------------------------------------------------------------

fn model(
    id: &str,
    name: &str,
    context: u64,
    max_output: u64,
    api_kind: &str,
    effort: &[&str],
) -> ModelInfo {
    ModelInfo {
        id: id.into(),
        name: name.into(),
        context: Some(context),
        max_output: Some(max_output),
        vision: true,
        reasoning_options: if effort.is_empty() {
            Vec::new()
        } else {
            vec![ReasoningOption::Effort {
                values: effort.iter().map(|value| (*value).into()).collect(),
            }]
        },
        tool_call: true,
        temperature: effort.is_empty(),
        family: None,
        api_kind: Some(api_kind.into()),
        free: false,
        canonical_id: None,
        pricing: None,
        note: None,
    }
}

/// A compact offline mirror of the daemon catalog.  The live catalog from
/// `/api/models` always wins; this list keeps the model deck useful before the
/// first fetch (and when the provider is offline).
pub fn fallback_models(provider_id: &str) -> Vec<ModelInfo> {
    match provider_id {
        "openai" => vec![
            model(
                "gpt-5.3-codex",
                "GPT-5.3 Codex",
                272_000,
                128_000,
                "openai-responses",
                &["none", "low", "medium", "high", "xhigh"],
            ),
            model(
                "gpt-5.2",
                "GPT-5.2",
                272_000,
                128_000,
                "openai-responses",
                &["none", "low", "medium", "high", "xhigh"],
            ),
            model(
                "gpt-5.1",
                "GPT-5.1",
                272_000,
                128_000,
                "openai-responses",
                &["none", "low", "medium", "high"],
            ),
            model("gpt-4.1", "GPT-4.1", 1_000_000, 32_768, "openai-chat", &[]),
            model(
                "o4-mini",
                "o4-mini",
                200_000,
                100_000,
                "openai-responses",
                &["low", "medium", "high"],
            ),
        ],
        "anthropic" => vec![
            model(
                "claude-opus-4-6",
                "Claude Opus 4.6",
                200_000,
                32_000,
                "anthropic",
                &["low", "medium", "high", "xhigh", "max"],
            ),
            model(
                "claude-sonnet-4-6",
                "Claude Sonnet 4.6",
                200_000,
                64_000,
                "anthropic",
                &["low", "medium", "high", "max"],
            ),
            model(
                "claude-haiku-4-5",
                "Claude Haiku 4.5",
                200_000,
                32_000,
                "anthropic",
                &["low", "medium", "high"],
            ),
        ],
        "google" => vec![
            model(
                "gemini-3-pro-preview",
                "Gemini 3 Pro",
                1_048_576,
                65_536,
                "gemini",
                &["minimal", "low", "medium", "high"],
            ),
            model(
                "gemini-2.5-pro",
                "Gemini 2.5 Pro",
                1_048_576,
                65_536,
                "gemini",
                &["minimal", "low", "medium", "high"],
            ),
            model(
                "gemini-2.5-flash",
                "Gemini 2.5 Flash",
                1_048_576,
                65_536,
                "gemini",
                &["minimal", "low", "medium", "high"],
            ),
        ],
        "deepseek" => vec![
            model(
                "deepseek-chat",
                "DeepSeek Chat",
                128_000,
                8_192,
                "openai-chat",
                &[],
            ),
            model(
                "deepseek-reasoner",
                "DeepSeek Reasoner",
                128_000,
                32_768,
                "openai-chat",
                &[],
            ),
        ],
        "openrouter" => vec![
            model(
                "anthropic/claude-sonnet-4.6",
                "Claude Sonnet 4.6",
                200_000,
                64_000,
                "openai-chat",
                &["low", "medium", "high"],
            ),
            model(
                "openai/gpt-5.2",
                "GPT-5.2",
                272_000,
                128_000,
                "openai-responses",
                &["low", "medium", "high"],
            ),
            model(
                "google/gemini-3-pro-preview",
                "Gemini 3 Pro",
                1_048_576,
                65_536,
                "openai-chat",
                &["low", "medium", "high"],
            ),
            model(
                "deepseek/deepseek-chat",
                "DeepSeek Chat",
                128_000,
                8_192,
                "openai-chat",
                &[],
            ),
        ],
        "opencode" => vec![
            model(
                "claude-sonnet-4-6",
                "Claude Sonnet 4.6",
                200_000,
                64_000,
                "anthropic",
                &["low", "medium", "high"],
            ),
            model(
                "gpt-5.3-codex",
                "GPT-5.3 Codex",
                272_000,
                128_000,
                "openai-responses",
                &["low", "medium", "high"],
            ),
            model(
                "gemini-2.5-pro",
                "Gemini 2.5 Pro",
                1_048_576,
                65_536,
                "gemini",
                &["low", "medium", "high"],
            ),
        ],
        "groq" => vec![model(
            "llama-3.3-70b-versatile",
            "Llama 3.3 70B",
            131_072,
            8_192,
            "openai-chat",
            &[],
        )],
        "mistral" => vec![model(
            "mistral-large-latest",
            "Mistral Large",
            131_072,
            32_768,
            "openai-chat",
            &[],
        )],
        "xai" => vec![
            model("grok-4", "Grok 4", 256_000, 64_000, "openai-chat", &[]),
            model(
                "grok-3-mini",
                "Grok 3 Mini",
                131_072,
                32_768,
                "openai-chat",
                &[],
            ),
        ],
        "together" => vec![model(
            "meta-llama/Llama-3.3-70B-Instruct-Turbo",
            "Llama 3.3 70B Turbo",
            131_072,
            8_192,
            "openai-chat",
            &[],
        )],
        "ollama" => vec![
            model(
                "qwen3-coder",
                "Qwen3 Coder",
                262_144,
                32_768,
                "openai-chat",
                &[],
            ),
            model("llama3.3", "Llama 3.3", 131_072, 8_192, "openai-chat", &[]),
            model(
                "deepseek-r1",
                "DeepSeek R1",
                131_072,
                32_768,
                "openai-chat",
                &[],
            ),
        ],
        "custom" => Vec::new(),
        _ => Vec::new(),
    }
}

pub fn api_kind_for(provider_id: &str, model_id: &str, model: Option<&ModelInfo>) -> String {
    if let Some(kind) = model
        .and_then(|m| m.api_kind.clone())
        .filter(|value| !value.is_empty())
    {
        return kind;
    }
    let def = provider(provider_id);
    if provider_id != "opencode" {
        return match def.map(|entry| entry.format) {
            Some("anthropic") => "anthropic".into(),
            Some("gemini") => "gemini".into(),
            _ => "openai-chat".into(),
        };
    }
    let id = model_id.to_lowercase();
    if id.contains("gemini") || id.contains("gemma") {
        "gemini".into()
    } else if id.contains("claude")
        || (id.contains("qwen") && (id.contains("flash") || id.contains("plus")))
    {
        "anthropic".into()
    } else if id.contains("gpt")
        || id.contains("grok")
        || id.contains("muse")
        || id.contains("codex")
    {
        "openai-responses".into()
    } else {
        "openai-chat".into()
    }
}

pub fn short_model_name(model: &str) -> String {
    if model.is_empty() || model == "—" {
        return model.to_string();
    }
    model.rsplit('/').next().unwrap_or(model).to_string()
}

pub fn pricing_label(model: &ModelInfo) -> String {
    match &model.pricing {
        Some(Pricing { input, output }) if *input > 0.0 || *output > 0.0 => {
            format!("${input:.2} in · ${output:.2} out / 1M")
        }
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Themes
// ---------------------------------------------------------------------------

pub const THEMES: &[(&str, &str, bool)] = &[
    ("light", "Light", false),
    ("dark", "Dark", true),
    ("system", "System", false),
];

pub fn theme_is_dark(theme: &str, prefers_dark: bool) -> bool {
    match theme {
        "dark" => true,
        "light" => false,
        "system" => prefers_dark,
        other => other.starts_with("ext-") && other.contains("dark"),
    }
}

pub fn normalize_theme(value: &str) -> String {
    if value == "system" || value == "light" || value == "dark" || is_theme_id(value) {
        value.to_string()
    } else {
        "system".into()
    }
}

fn is_theme_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '-'))
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

pub const PERMISSION_MODES: &[(&str, &str, &str)] = &[
    (
        "ask",
        "Ask first",
        "Confirm shell commands, edits and git changes before they run.",
    ),
    (
        "accept-edits",
        "Accept edits",
        "Apply file edits automatically; still confirm shell and git.",
    ),
    (
        "full",
        "Full access",
        "Run every enabled tool without asking. Use only in trusted folders.",
    ),
];

const WRITE_TOOLS: &[&str] = &["write_file", "edit_file", "rewrite_file"];
const GUARDED_TOOLS: &[&str] = &["shell", "git", "subagent"];

pub fn permission_mode(tools: &BTreeMap<String, ToolSetting>) -> &'static str {
    let writes_auto = WRITE_TOOLS.iter().all(|tool| {
        tools
            .get(*tool)
            .map(|t| t.approval == "auto")
            .unwrap_or(false)
    });
    let guarded_auto = GUARDED_TOOLS.iter().all(|tool| {
        tools
            .get(*tool)
            .map(|t| t.approval == "auto")
            .unwrap_or(false)
    });
    if writes_auto && guarded_auto {
        "full"
    } else if writes_auto {
        "accept-edits"
    } else {
        "ask"
    }
}

pub fn permission_tools(
    tools: &BTreeMap<String, ToolSetting>,
    mode: &str,
) -> BTreeMap<String, ToolSetting> {
    let mut next = BTreeMap::new();
    for (key, setting) in tools {
        let mut setting = setting.clone();
        let mutating = WRITE_TOOLS.contains(&key.as_str()) || GUARDED_TOOLS.contains(&key.as_str());
        setting.approval = match mode {
            "full" => "auto".into(),
            "accept-edits" => {
                if WRITE_TOOLS.contains(&key.as_str()) {
                    "auto".into()
                } else if GUARDED_TOOLS.contains(&key.as_str()) {
                    "ask".into()
                } else {
                    setting.approval
                }
            }
            _ => {
                if mutating {
                    "ask".into()
                } else {
                    setting.approval
                }
            }
        };
        next.insert(key.clone(), setting);
    }
    next
}

pub fn permission_label(mode: &str) -> &'static str {
    PERMISSION_MODES
        .iter()
        .find(|entry| entry.0 == mode)
        .map(|entry| entry.1)
        .unwrap_or("Ask first")
}

pub fn provider_hint(
    settings: &AppSettings,
    statuses: &[crate::model::types::ProviderStatus],
) -> String {
    if let Some(status) = statuses.iter().find(|entry| entry.id == settings.provider) {
        if status.configured {
            return if settings.provider == "ollama" {
                "local".into()
            } else {
                "your key".into()
            };
        }
    }
    if provider(&settings.provider)
        .map(|p| p.keyless)
        .unwrap_or(false)
    {
        return "local".into();
    }
    "Add a provider key".into()
}

pub fn merge_provider_models(
    provider_id: &str,
    live: Vec<ModelInfo>,
    errors: &HashMap<String, String>,
) -> Vec<ModelInfo> {
    if !live.is_empty() {
        return live;
    }
    if errors.contains_key(provider_id) {
        return Vec::new();
    }
    fallback_models(provider_id)
}
