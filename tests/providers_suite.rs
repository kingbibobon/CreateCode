//! Integration tests for provider metadata, routing, effort and themes.

use createcode::model::providers::{self, PROVIDERS, THEMES};
use createcode::model::types::{
    AppSettings, ModelInfo, Pricing, ProviderCredentials, ReasoningOption,
};

fn model_with_efforts(values: &[&str]) -> ModelInfo {
    ModelInfo {
        id: "test".into(),
        name: "Test".into(),
        reasoning_options: vec![ReasoningOption::Effort {
            values: values.iter().map(|value| (*value).to_string()).collect(),
        }],
        ..ModelInfo::default()
    }
}

#[test]
fn provider_definitions_are_unique_and_usable() {
    let mut ids = std::collections::HashSet::new();
    for provider in PROVIDERS {
        assert!(ids.insert(provider.id), "duplicate id {}", provider.id);
        assert!(!provider.name.trim().is_empty());
        if provider.id != "custom" {
            assert!(!provider.base_url.trim().is_empty());
        }
        assert!(
            ["openai", "anthropic", "gemini", "custom"].contains(&provider.format),
            "unexpected format {}",
            provider.format
        );
        if provider.id != "custom" && provider.id != "ollama" {
            assert!(provider.base_url.starts_with("https://"));
        }
    }
    assert!(PROVIDERS.len() >= 10);
}

#[test]
fn provider_lookup_has_a_safe_fallback() {
    assert_eq!(providers::provider_name("openai"), "OpenAI");
    assert_eq!(
        providers::provider_name("missing-provider"),
        "missing-provider"
    );
    assert!(providers::provider("anthropic").is_some());
    assert!(providers::provider("nope").is_none());
    assert!(providers::provider_exists("google"));
    assert!(!providers::provider_exists("nope"));
}

#[test]
fn api_routing_follows_the_provider_and_model() {
    assert_eq!(
        providers::api_kind_for("openai", "gpt-4.1", None),
        "openai-chat"
    );
    assert_eq!(
        providers::api_kind_for("anthropic", "claude-opus-4-6", None),
        "anthropic"
    );
    assert_eq!(
        providers::api_kind_for("google", "gemini-2.5-pro", None),
        "gemini"
    );
    assert_eq!(
        providers::api_kind_for("opencode", "claude-sonnet-4-6", None),
        "anthropic"
    );
    assert_eq!(
        providers::api_kind_for("opencode", "gemini-2.5-pro", None),
        "gemini"
    );
    assert_eq!(
        providers::api_kind_for("opencode", "gpt-5.3-codex", None),
        "openai-responses"
    );
    assert_eq!(
        providers::api_kind_for("opencode", "unknown-model", None),
        "openai-chat"
    );

    let explicit = ModelInfo {
        api_kind: Some("gemini".into()),
        ..ModelInfo::default()
    };
    assert_eq!(
        providers::api_kind_for("openai", "anything", Some(&explicit)),
        "gemini"
    );
}

#[test]
fn fallback_catalogs_are_complete() {
    for provider in PROVIDERS {
        let models = providers::fallback_models(provider.id);
        if provider.id == "custom" {
            assert!(models.is_empty());
            continue;
        }
        assert!(!models.is_empty(), "{} has no fallback models", provider.id);
        for model in models {
            assert!(!model.id.trim().is_empty());
            assert!(!model.name.trim().is_empty());
            assert!(model.context.unwrap_or(0) > 0);
            assert!(model.max_output.unwrap_or(0) > 0);
            assert!(!model.api_kind.clone().unwrap_or_default().is_empty());
        }
    }
}

#[test]
fn effort_values_are_sorted_for_display() {
    let model = model_with_efforts(&["high", "low", "medium"]);
    assert_eq!(
        providers::effort_options(Some(&model)),
        vec!["low".to_string(), "medium".to_string(), "high".to_string()]
    );
    assert_eq!(providers::effort_values(Some(&model)).len(), 3);
    assert!(providers::effort_options(None).is_empty());

    let model = ModelInfo::default();
    assert!(providers::effort_options(Some(&model)).is_empty());
}

#[test]
fn effort_labels_and_descriptions_cover_known_values() {
    assert_eq!(providers::effort_label("none"), "None");
    assert_eq!(providers::effort_label("minimal"), "Minimal");
    assert_eq!(providers::effort_label("xhigh"), "Extra high");
    assert_eq!(providers::effort_label("max"), "Max");
    assert_eq!(providers::effort_label("unknown"), "Medium");
    for value in [
        "none", "minimal", "low", "medium", "high", "xhigh", "max", "nope",
    ] {
        assert!(!providers::effort_description(value).is_empty());
    }
}

#[test]
fn pricing_label_formats_or_stays_empty() {
    let free = ModelInfo::default();
    assert_eq!(providers::pricing_label(&free), "");
    let priced = ModelInfo {
        pricing: Some(Pricing {
            input: 1.0,
            output: 2.0,
        }),
        ..ModelInfo::default()
    };
    assert_eq!(
        providers::pricing_label(&priced),
        "$1.00 in · $2.00 out / 1M"
    );
}

#[test]
fn permission_mode_reflects_tool_approvals() {
    // Defaults keep shell, git and subagent behind approval, so edits are the
    // only auto-approved group.
    let edits = AppSettings::default();
    assert_eq!(providers::permission_mode(&edits.tools), "accept-edits");

    let mut ask = edits.clone();
    for tool in ["write_file", "edit_file", "rewrite_file"] {
        if let Some(setting) = ask.tools.get_mut(tool) {
            setting.approval = "ask".into();
        }
    }
    assert_eq!(providers::permission_mode(&ask.tools), "ask");

    let mut full = edits.clone();
    for tool in ["shell", "git", "subagent"] {
        if let Some(setting) = full.tools.get_mut(tool) {
            setting.approval = "auto".into();
        }
    }
    assert_eq!(providers::permission_mode(&full.tools), "full");

    let labels: Vec<&str> = providers::PERMISSION_MODES
        .iter()
        .map(|(_, label, _)| *label)
        .collect();
    assert_eq!(labels, vec!["Ask first", "Accept edits", "Full access"]);
}

#[test]
fn tool_settings_fall_back_to_their_defaults() {
    let mut settings = AppSettings::default();
    assert!(settings.tool_enabled("read_file"));
    assert_eq!(settings.tool("shell").approval, "ask");
    assert_eq!(settings.tool("read_file").approval, "auto");
    assert_eq!(settings.tool("completely-unknown").approval, "auto");

    if let Some(setting) = settings.tools.get_mut("read_file") {
        setting.enabled = false;
    }
    assert!(!settings.tool_enabled("read_file"));
}

#[test]
fn custom_base_urls_override_provider_defaults() {
    let mut settings = AppSettings::default();
    let default = providers::base_url(&settings, "openai");
    assert!(default.starts_with("https://api.openai.com"));

    settings.providers.insert(
        "openai".into(),
        ProviderCredentials {
            base_url: Some("http://localhost:1234/v1".into()),
        },
    );
    assert_eq!(
        providers::base_url(&settings, "openai"),
        "http://localhost:1234/v1"
    );
    assert_eq!(
        providers::base_url(&settings, "anthropic"),
        "https://api.anthropic.com/v1"
    );
}

#[test]
fn credentials_are_reported_for_keyless_and_custom_providers() {
    let mut settings = AppSettings::default();
    settings.provider = "ollama".into();
    assert!(settings.has_credentials());

    settings.provider = "custom".into();
    settings.providers.remove("custom");
    assert!(!settings.has_credentials());
    settings.providers.insert(
        "custom".into(),
        ProviderCredentials {
            base_url: Some("https://example.test/v1".into()),
        },
    );
    assert!(settings.has_credentials());

    settings.provider = "openai".into();
    assert!(settings.has_credentials());
}

#[test]
fn short_model_names_strip_the_namespace() {
    assert_eq!(
        providers::short_model_name("meta-llama/Llama-3.3-70B"),
        "Llama-3.3-70B"
    );
    assert_eq!(providers::short_model_name("gpt-5"), "gpt-5");
    assert_eq!(providers::short_model_name("—"), "—");
    assert_eq!(providers::short_model_name(""), "");
}

#[test]
fn theme_helpers_resolve_system_and_extension_themes() {
    assert_eq!(THEMES.len(), 3);
    assert!(!providers::theme_is_dark("light", true));
    assert!(providers::theme_is_dark("dark", false));
    assert!(providers::theme_is_dark("system", true));
    assert!(!providers::theme_is_dark("system", false));
    assert!(providers::theme_is_dark("ext-demo-midnight-dark", false));
    assert!(!providers::theme_is_dark("ext-demo-light", true));
}

#[test]
fn theme_normalisation_rejects_unknown_values() {
    assert_eq!(providers::normalize_theme("light"), "light");
    assert_eq!(providers::normalize_theme("dark"), "dark");
    assert_eq!(providers::normalize_theme("system"), "system");
    assert_eq!(providers::normalize_theme("ext-demo-dark"), "ext-demo-dark");
    // Lowercase single-word ids are kept so extension themes can register.
    assert_eq!(providers::normalize_theme("neon"), "neon");
    assert_eq!(providers::normalize_theme("Neon"), "system");
    assert_eq!(providers::normalize_theme("has spaces"), "system");
}
