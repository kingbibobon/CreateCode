//! The settings modal: providers, models, chat, tools, appearance, workspace,
//! usage and about.

use iced::widget::{button, column, container, row, scrollable, slider, text, text_editor, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::providers;
use crate::model::types::{now_ms, AgentMode, APP_VERSION};
use crate::model::usage::{self, UsageRange};
use crate::store::{App, Message, SettingsTab, UsageTab};

fn toggle_line<'a>(
    title: impl Into<String>,
    hint: impl Into<String>,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    row![
        column![
            text(title.into()).size(13).color(t.ink),
            text(hint.into()).size(11).color(t.faint),
        ]
        .spacing(1)
        .width(Length::Fill),
        widgets::toggle(value, on_toggle, t),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn tabs<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(2).width(Length::Fixed(180.0));
    for tab in SettingsTab::ALL {
        let active = app.settings_tab == tab;
        body = body.push(
            button(
                row![
                    text(tab.label())
                        .size(12.5)
                        .color(if active { t.ink } else { t.muted }),
                    Space::new().width(Length::Fill),
                ]
                .align_y(Alignment::Center),
            )
            .on_press(Message::SettingsTab(tab))
            .padding(Padding::from([7, 9]))
            .width(Length::Fill)
            .style(theme::button_style(
                t,
                if active {
                    Some(theme::alpha(t.ink, 0.08))
                } else {
                    None
                },
                if active { t.ink } else { t.muted },
                8.0,
                None,
            )),
        );
    }
    body.into()
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

fn providers_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(widgets::section_label("Providers", t));
    if app.providers.is_empty() {
        body = body.push(
            text("No providers reported by the daemon.")
                .size(12)
                .color(t.faint),
        );
    }
    let mut list: Vec<Element<'a, Message>> = Vec::new();
    for provider in &app.providers {
        let active = app.settings.provider == provider.id;
        let name = if provider.name.trim().is_empty() {
            providers::provider_name(&provider.id).to_string()
        } else {
            provider.name.clone()
        };
        let status = if provider.configured {
            "Connected"
        } else if provider.keyless {
            "Keyless"
        } else {
            "Needs a key"
        };
        let status_color = if provider.configured || provider.keyless {
            t.success
        } else {
            t.warning
        };
        let info = column![
            row![
                text(name).size(13).color(t.ink),
                text(provider.format.clone()).size(10.5).color(t.faint),
                Space::new().width(Length::Fill),
                text(status.to_string()).size(10.5).color(status_color),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
            text(provider.hint.clone()).size(11).color(t.muted),
        ]
        .spacing(2)
        .width(Length::Fill);
        list.push(
            row![
                info,
                if active {
                    widgets::badge("Selected", t)
                } else {
                    widgets::quiet("Use", Message::SetProvider(provider.id.clone()), t)
                },
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        );
    }
    body = body.push(widgets::list_box(list, t));

    body = body.push(widgets::section_label("API key", t));
    body = body.push(
        row![
            widgets::secret_field(
                &app.provider_key,
                "Paste the key for the selected provider",
                Message::ProviderKeyChanged,
                t
            ),
            widgets::suggested("Save key", Message::SaveProviderKey, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    body = body.push(
        text("Keys are encrypted by the local daemon in ~/.createcode/secrets.enc. The UI only sees a masked hint.")
            .size(11)
            .color(t.faint),
    );

    body = body.push(widgets::section_label("Custom base URL", t));
    body = body.push(
        row![
            widgets::text_field(
                &app.custom_base,
                "https://api.example.com/v1",
                Message::CustomBaseChanged,
                t
            ),
            widgets::outlined("Save URL", Message::SaveCustomBase, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );

    body = body.push(widgets::divider(t));
    body = body.push(
        row![
            widgets::danger("Reset settings", Message::ResetSettings, t),
            widgets::outlined("Reset conversations", Message::ResetChats, t),
        ]
        .spacing(8),
    );
    body.into()
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

fn models_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(8).width(Length::Fill);
    let provider = providers::provider_name(&app.settings.provider);
    body = body.push(widgets::section_label(format!("Models · {provider}"), t));
    if let Some(note) = app.model_note.get(&app.settings.provider) {
        if !note.trim().is_empty() {
            body = body.push(text(note.clone()).size(11).color(t.warning));
        }
    }
    let options = app.model_options();
    if options.is_empty() {
        body = body.push(
            text("No models for this provider yet.")
                .size(12)
                .color(t.faint),
        );
    } else {
        let mut list: Vec<Element<'a, Message>> = Vec::new();
        for model in &options {
            let active = app.settings.model == model.id;
            let mut line = row![column![
                text(if model.name.trim().is_empty() {
                    model.id.clone()
                } else {
                    model.name.clone()
                })
                .size(12.5)
                .color(t.ink),
                text(model.id.clone()).size(10).color(t.faint),
            ]
            .spacing(1)
            .width(Length::Fill),]
            .spacing(8)
            .align_y(Alignment::Center);
            if let Some(context) = model.context {
                line = line.push(
                    text(format!("{} ctx", usage::format_tokens(context)))
                        .size(10.5)
                        .color(t.faint),
                );
            }
            let price = providers::pricing_label(model);
            if !price.is_empty() {
                line = line.push(text(price).size(10.5).color(t.faint));
            }
            if active {
                line = line.push(icons::icon(icons::CHECK, 13.0).color(t.accent));
            }
            list.push(
                button(line)
                    .on_press(Message::SetModel(model.id.clone()))
                    .padding(Padding::from([6, 8]))
                    .width(Length::Fill)
                    .style(theme::button_style(
                        t,
                        if active {
                            Some(theme::alpha(t.accent, if t.dark { 0.20 } else { 0.10 }))
                        } else {
                            None
                        },
                        t.ink,
                        9.0,
                        None,
                    ))
                    .into(),
            );
        }
        body = body.push(widgets::list_box(list, t));
    }

    let efforts = providers::effort_options(app.active_model());
    if !efforts.is_empty() {
        body = body.push(widgets::section_label("Reasoning effort", t));
        let choices = efforts
            .iter()
            .map(|effort| {
                (
                    providers::effort_label(effort).to_string(),
                    app.settings.effort == *effort,
                    Message::SetEffort(effort.clone()),
                )
            })
            .collect::<Vec<_>>();
        body = body.push(widgets::segmented(choices, t));
        body = body.push(
            text(providers::effort_description(&app.settings.effort))
                .size(11)
                .color(t.faint),
        );
    }

    body = body.push(widgets::section_label("Temperature", t));
    body = body.push(
        row![
            slider(0.0..=2.0, app.settings.temperature, Message::SetTemperature)
                .step(0.1f64)
                .width(Length::Fill),
            text(format!("{:.1}", app.settings.temperature))
                .size(12)
                .color(t.muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    body = body.push(widgets::section_label("Max output tokens", t));
    body = body.push(
        row![
            slider(
                256u32..=32768u32,
                app.settings.max_tokens,
                Message::SetMaxTokens
            )
            .step(256u32)
            .width(Length::Fill),
            text(app.settings.max_tokens.to_string())
                .size(12)
                .color(t.muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );

    body = body.push(widgets::section_label("System prompt", t));
    body = body.push(
        text_editor(&app.system_prompt_editor)
            .on_action(Message::SystemPromptAction)
            .height(Length::Fixed(150.0))
            .padding(Padding::from(8))
            .size(12)
            .style(theme::editor_style(t, t.card, 10.0)),
    );
    body = body.push(
        row![
            Space::new().width(Length::Fill),
            widgets::suggested("Save prompt", Message::SaveSystemPrompt, t),
        ]
        .spacing(6),
    );
    body = body.push(toggle_line(
        "Show token estimate",
        "Display approximate output tokens under replies.",
        app.settings.show_token_estimate,
        Message::SetShowTokens,
        t,
    ));
    body.into()
}

// ---------------------------------------------------------------------------
// Chat
// ---------------------------------------------------------------------------

fn chat_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(10).width(Length::Fill);
    body = body.push(widgets::section_label("Permissions", t));
    let permission = providers::permission_mode(&app.settings.tools);
    let choices = providers::PERMISSION_MODES
        .iter()
        .map(|(id, label, _)| {
            (
                (*label).to_string(),
                permission == *id,
                Message::SetPermission((*id).to_string()),
            )
        })
        .collect::<Vec<_>>();
    body = body.push(widgets::segmented(choices, t));
    body = body.push(
        text(
            providers::PERMISSION_MODES
                .iter()
                .find(|(id, _, _)| *id == permission)
                .map(|(_, _, hint)| *hint)
                .unwrap_or(""),
        )
        .size(11)
        .color(t.faint),
    );

    body = body.push(widgets::section_label("Mode", t));
    body = body.push(widgets::segmented(
        vec![
            (
                "Build".to_string(),
                app.settings.mode == AgentMode::Build,
                Message::SetMode(AgentMode::Build),
            ),
            (
                "Plan".to_string(),
                app.settings.mode == AgentMode::Plan,
                Message::SetMode(AgentMode::Plan),
            ),
        ],
        t,
    ));

    body = body.push(widgets::section_label("Text size", t));
    body = body.push(
        row![
            slider(
                12.0..=22.0,
                app.settings.chat_font_size,
                Message::SetChatFontSize
            )
            .step(0.5f32)
            .width(Length::Fill),
            text(format!("{:.0}px", app.settings.chat_font_size))
                .size(12)
                .color(t.muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );

    body = body.push(widgets::section_label("Work detail", t));
    body = body.push(widgets::segmented(
        vec![
            (
                "Concise".to_string(),
                app.settings.work_detail == "concise",
                Message::SetWorkDetail("concise".into()),
            ),
            (
                "Detailed".to_string(),
                app.settings.work_detail == "detailed",
                Message::SetWorkDetail("detailed".into()),
            ),
        ],
        t,
    ));

    body = body.push(toggle_line(
        "Collapse finished tool runs",
        "Fold long tool sequences into a single row.",
        app.settings.auto_collapse_work,
        Message::SetAutoCollapse,
        t,
    ));
    body = body.push(toggle_line(
        "AI session titles",
        "Name conversations with the active model.",
        app.settings.ai_session_titles,
        Message::SetAiTitles,
        t,
    ));
    body = body.push(toggle_line(
        "Show mascot",
        "Draw the sparkle mascot on the welcome screen.",
        app.settings.show_mascot,
        Message::SetShowMascot,
        t,
    ));
    body.into()
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

fn tools_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(widgets::section_label("Built-in tools", t));
    let mut list: Vec<Element<'a, Message>> = Vec::new();
    for (name, _) in crate::model::types::BUILTIN_TOOLS {
        let setting = app.settings.tool(name);
        let name_string = (*name).to_string();
        let approval = if setting.approval == "ask" {
            "Ask"
        } else {
            "Auto"
        };
        list.push(
            row![
                column![
                    text(crate::model::toolmeta::label(name))
                        .size(12.5)
                        .color(t.ink),
                    text(if setting.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    })
                    .size(10.5)
                    .color(t.faint),
                ]
                .spacing(1)
                .width(Length::Fill),
                widgets::toggle(
                    setting.enabled,
                    {
                        let name = name_string.clone();
                        move |value| Message::SetToolEnabled(name.clone(), value)
                    },
                    t
                ),
                button(text(approval).size(11).color(t.muted))
                    .on_press(Message::SetToolApproval(
                        name_string.clone(),
                        if setting.approval == "ask" {
                            "auto".to_string()
                        } else {
                            "ask".to_string()
                        },
                    ))
                    .padding(Padding::from([4, 8]))
                    .style(theme::outlined_button(t)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        );
    }
    body = body.push(widgets::list_box(list, t));

    body = body.push(widgets::section_label("Web search", t));
    body = body.push(toggle_line(
        "Enable web search",
        "Let the agent fetch current results with your search key.",
        app.settings.web_search_enabled,
        Message::SetWebSearch,
        t,
    ));
    let search_providers = ["duckduckgo", "tavily", "serper", "brave"];
    body = body.push(widgets::segmented(
        search_providers
            .iter()
            .map(|id| {
                (
                    (*id).to_string(),
                    app.settings.search_provider == *id,
                    Message::SetSearchProvider((*id).to_string()),
                )
            })
            .collect::<Vec<_>>(),
        t,
    ));
    body = body.push(
        row![
            widgets::secret_field(
                &app.search_key,
                "Search API key (not needed for DuckDuckGo)",
                Message::SearchKeyChanged,
                t
            ),
            widgets::outlined("Save", Message::SaveSearchKey, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    body.into()
}

// ---------------------------------------------------------------------------
// Appearance
// ---------------------------------------------------------------------------

fn appearance_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(10).width(Length::Fill);
    body = body.push(widgets::section_label("Theme", t));
    body = body.push(widgets::segmented(
        ["system", "light", "dark"]
            .iter()
            .map(|id| {
                (
                    match *id {
                        "light" => "Light",
                        "dark" => "Dark",
                        _ => "System",
                    }
                    .to_string(),
                    app.settings.theme == *id,
                    Message::SetTheme((*id).to_string()),
                )
            })
            .collect::<Vec<_>>(),
        t,
    ));
    body = body.push(widgets::section_label("Interface style", t));
    body = body.push(widgets::segmented(
        vec![
            (
                "Default".to_string(),
                app.settings.ui_style == "default",
                Message::SetUiStyle("default".into()),
            ),
            (
                "Liquid Glass".to_string(),
                app.settings.ui_style == "glass",
                Message::SetUiStyle("glass".into()),
            ),
        ],
        t,
    ));
    body = body.push(
        text("Default is the flat Adwaita surface. Liquid Glass adds the translucent style from the web app.")
            .size(11)
            .color(t.faint),
    );

    let swatches = [
        ("Canvas", t.canvas),
        ("Raised", t.raised),
        ("Line", t.line),
        ("Ink", t.ink),
        ("Accent", t.accent),
        ("Success", t.success),
        ("Warning", t.warning),
        ("Danger", t.danger),
    ];
    let mut grid = column![].spacing(4);
    for chunk in swatches.chunks(4) {
        let mut line = row![].spacing(6);
        for (name, color) in chunk {
            line = line.push(
                container(
                    column![
                        container(Space::new().width(Length::Fill).height(26))
                            .width(Length::Fill)
                            .style(theme::container_style(t, Some(*color), 7.0, None)),
                        text(*name).size(10).color(t.faint),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                )
                .width(Length::Fill),
            );
        }
        grid = grid.push(line);
    }
    body = body.push(widgets::section_label("Tokens", t));
    body = body.push(grid);
    body.into()
}

// ---------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------

fn workspace_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(widgets::section_label("Current workspace", t));
    body = body.push(widgets::list_box(
        vec![
            widgets::stat_row(
                "Folder",
                if app.workspace.name.trim().is_empty() {
                    "—".to_string()
                } else {
                    app.workspace.name.clone()
                },
                t,
            ),
            widgets::separator_row(t),
            widgets::stat_row(
                "Path",
                if app.workspace.root.trim().is_empty() {
                    "No folder open".to_string()
                } else {
                    app.workspace.root.clone()
                },
                t,
            ),
            widgets::separator_row(t),
            widgets::stat_row(
                "Available",
                (if app.workspace.available { "Yes" } else { "No" }).to_string(),
                t,
            ),
        ],
        t,
    ));
    if !app.workspace.error.trim().is_empty() {
        body = body.push(text(app.workspace.error.clone()).size(11.5).color(t.danger));
    }
    body = body.push(
        row![
            widgets::suggested(
                "Open folder…",
                Message::OpenModal(crate::store::Modal::Workspace),
                t
            ),
            widgets::outlined("Refresh", Message::RefreshWorkspace, t),
            widgets::danger("Forget folder", Message::ForgetWorkspace, t),
        ]
        .spacing(7),
    );

    body = body.push(widgets::section_label("Project instructions", t));
    body = body.push(match &app.project_instructions {
        Some((file, content)) => widgets::list_box(
            vec![
                container(text(file.clone()).size(11).color(t.faint))
                    .padding(Padding::from([7, 12]))
                    .into(),
                container(
                    text(content.clone())
                        .size(11.5)
                        .color(t.ink)
                        .font(iced::Font::MONOSPACE),
                )
                .padding(Padding::from([7, 12]))
                .into(),
            ],
            t,
        ),
        None => container(
            text("No AGENTS.md or CLAUDE.md in this workspace.")
                .size(11.5)
                .color(t.faint),
        )
        .padding(Padding::from([8, 0]))
        .into(),
    });

    body = body.push(widgets::section_label("Git", t));
    let mut git: Vec<Element<'a, Message>> = Vec::new();
    if app.git.available {
        git.push(widgets::stat_row("Branch", app.git.branch.clone(), t));
        git.push(widgets::separator_row(t));
        git.push(widgets::stat_row(
            "Changes",
            app.git.entries.len().to_string(),
            t,
        ));
        for entry in app.git.entries.iter().take(6) {
            git.push(
                container(
                    row![
                        text(entry.status.clone())
                            .size(11)
                            .color(t.warning)
                            .font(iced::Font::MONOSPACE),
                        text(entry.path.clone()).size(11).color(t.muted),
                    ]
                    .spacing(8),
                )
                .padding(Padding::from([3, 12]))
                .width(Length::Fill)
                .into(),
            );
        }
    } else {
        git.push(
            text(if app.git.error.trim().is_empty() {
                "This folder is not a Git repository."
            } else {
                app.git.error.as_str()
            })
            .size(11.5)
            .color(t.faint)
            .into(),
        );
    }
    body = body.push(widgets::list_box(git, t));
    body.into()
}

// ---------------------------------------------------------------------------
// Usage
// ---------------------------------------------------------------------------

fn usage_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let stats = usage::compute_usage(&app.chats, app.usage_range, now_ms());
    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(widgets::segmented(
        vec![
            (
                "Overview".to_string(),
                app.usage_tab == UsageTab::Overview,
                Message::SetUsageTab(UsageTab::Overview),
            ),
            (
                "Models".to_string(),
                app.usage_tab == UsageTab::Models,
                Message::SetUsageTab(UsageTab::Models),
            ),
        ],
        t,
    ));
    body = body.push(widgets::segmented(
        vec![
            (
                "All".to_string(),
                app.usage_range == UsageRange::All,
                Message::SetUsageRange(UsageRange::All),
            ),
            (
                "30d".to_string(),
                app.usage_range == UsageRange::Days30,
                Message::SetUsageRange(UsageRange::Days30),
            ),
            (
                "7d".to_string(),
                app.usage_range == UsageRange::Days7,
                Message::SetUsageRange(UsageRange::Days7),
            ),
        ],
        t,
    ));
    match app.usage_tab {
        UsageTab::Overview => {
            body = body.push(widgets::list_box(
                vec![
                    widgets::stat_row("Sessions", stats.sessions.to_string(), t),
                    widgets::separator_row(t),
                    widgets::stat_row("Messages", stats.messages.to_string(), t),
                    widgets::separator_row(t),
                    widgets::stat_row("Tokens", usage::format_tokens(stats.tokens), t),
                    widgets::separator_row(t),
                    widgets::stat_row("Estimated cost", usage::format_credits(stats.cost), t),
                    widgets::separator_row(t),
                    widgets::stat_row("Active days", stats.active_days.to_string(), t),
                    widgets::separator_row(t),
                    widgets::stat_row("Peak hour", stats.peak_hour.clone(), t),
                    widgets::separator_row(t),
                    widgets::stat_row(
                        "Favorite model",
                        if stats.favorite_model == "—" {
                            "—".to_string()
                        } else {
                            usage::short_model_name(&stats.favorite_model)
                        },
                        t,
                    ),
                ],
                t,
            ));
        }
        UsageTab::Models => {
            if stats.models.is_empty() {
                body = body.push(
                    text("No model usage in this range.")
                        .size(12)
                        .color(t.faint),
                );
            } else {
                let rows = stats
                    .models
                    .iter()
                    .map(|model| {
                        widgets::stat_row(
                            usage::short_model_name(&model.model),
                            format!(
                                "{} · {} msg",
                                usage::format_tokens(model.tokens),
                                model.messages
                            ),
                            t,
                        )
                    })
                    .collect::<Vec<_>>();
                body = body.push(widgets::list_box(rows, t));
            }
        }
    }
    body.into()
}

// ---------------------------------------------------------------------------
// About
// ---------------------------------------------------------------------------

fn about_tab<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(
        row![
            container(icons::icon(icons::SPARKLES, 20.0).color(t.on_accent))
                .padding(12)
                .style(theme::container_style(t, Some(t.accent), 16.0, None)),
            column![
                widgets::bold("CreateCode", 18.0, t.ink),
                text(format!("Version {APP_VERSION} · Rust + Iced"))
                    .size(12)
                    .color(t.muted),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    body = body.push(widgets::list_box(
        vec![
            widgets::stat_row("Data folder", app.data_dir.clone(), t),
            widgets::separator_row(t),
            widgets::stat_row("Platform", app.platform.clone(), t),
            widgets::separator_row(t),
            widgets::stat_row("OS", app.os.clone(), t),
            widgets::separator_row(t),
            widgets::stat_row("Architecture", app.arch.clone(), t),
            widgets::separator_row(t),
            widgets::stat_row("Shell", app.shell.clone(), t),
        ],
        t,
    ));
    body = body.push(
        text("CreateCode is an independent local-first client. Provider keys, chats and extensions never leave this machine except for the provider calls you make.")
            .size(11.5)
            .color(t.faint),
    );
    body = body.push(
        row![
            widgets::outlined("Restart daemon", Message::RestartDaemon, t),
            widgets::outlined("Reset settings", Message::ResetSettings, t),
            widgets::danger("Reset conversations", Message::ResetChats, t),
        ]
        .spacing(7),
    );
    body.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let content = match app.settings_tab {
        SettingsTab::Providers => providers_tab(app, t),
        SettingsTab::Models => models_tab(app, t),
        SettingsTab::Chat => chat_tab(app, t),
        SettingsTab::Tools => tools_tab(app, t),
        SettingsTab::Appearance => appearance_tab(app, t),
        SettingsTab::Workspace => workspace_tab(app, t),
        SettingsTab::Usage => usage_tab(app, t),
        SettingsTab::About => about_tab(app, t),
    };
    let description = match app.settings_tab {
        SettingsTab::Providers => "Providers and encrypted keys.",
        SettingsTab::Models => "Live models, reasoning effort and defaults.",
        SettingsTab::Chat => "Permissions, display and conversation behaviour.",
        SettingsTab::Tools => "What the agent can do, and when it must ask.",
        SettingsTab::Appearance => "Theme and interface style.",
        SettingsTab::Workspace => "The open folder, instructions and Git state.",
        SettingsTab::Usage => "Tokens, sessions and model activity.",
        SettingsTab::About => "Build and local data details.",
    };
    let body = row![
        container(tabs(app, t))
            .width(Length::Fixed(180.0))
            .height(Length::Fill)
            .padding(Padding::from([4, 6])),
        widgets::divider(t),
        container(
            scrollable(
                container(content)
                    .width(Length::Fill)
                    .padding(Padding::from([2, 14])),
            )
            .style(theme::scroll_style(t))
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from(8)),
    ]
    .height(Length::Fill);

    widgets::modal(t, 920.0, 620.0, "Settings", description, body.into())
}
