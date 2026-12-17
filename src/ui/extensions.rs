//! The extensions panel: sandbox/trust state, risk, capabilities and actions.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::ExtensionInfo;
use crate::store::{App, Message};

fn risk_color(level: &str, t: Tokens) -> iced::Color {
    match level {
        "high" | "critical" => t.danger,
        "medium" => t.warning,
        "low" => t.accent,
        _ => t.faint,
    }
}

fn extension_card<'a>(
    _app: &App,
    index: usize,
    extension: &ExtensionInfo,
    t: Tokens,
) -> Element<'a, Message> {
    let trusted = extension.is_trusted();
    let state_color = if trusted { t.warning } else { t.success };
    let state_label = if trusted { "Trusted" } else { "Sandbox" };

    let mut capabilities: Vec<String> = Vec::new();
    if let Some(summary) = &extension.summary {
        if summary.renderer {
            capabilities.push("UI".into());
        }
        if summary.server {
            capabilities.push("daemon".into());
        }
        if summary.styles > 0 {
            capabilities.push(format!("{} styles", summary.styles));
        }
        if summary.themes > 0 {
            capabilities.push(format!("{} themes", summary.themes));
        }
        if summary.web_patches > 0 {
            capabilities.push(format!("{} web patches", summary.web_patches));
        }
        if summary.server_patches > 0 {
            capabilities.push(format!("{} server patches", summary.server_patches));
        }
    }

    let header = row![
        container(icons::icon(icons::PUZZLE, 13.0).color(t.syn_keyword))
            .padding(5)
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.syn_keyword, 0.12)),
                8.0,
                None
            )),
        column![
            row![
                text(extension.name.clone()).size(13).color(t.ink),
                text(format!("v{}", extension.version))
                    .size(10.5)
                    .color(t.faint),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(format!(
                "{} · {}",
                if extension.author.trim().is_empty() {
                    "unknown author"
                } else {
                    extension.author.as_str()
                },
                if capabilities.is_empty() {
                    "no code".to_string()
                } else {
                    capabilities.join(" · ")
                }
            ))
            .size(10.5)
            .color(t.faint),
        ]
        .spacing(1)
        .width(Length::Fill),
        widgets::pill(
            state_label.to_string(),
            state_color,
            theme::alpha(state_color, 0.14),
            999.0,
        ),
        if extension.risk_level() != "none" {
            widgets::pill(
                format!("{} risk", extension.risk_level()),
                risk_color(extension.risk_level(), t),
                theme::alpha(risk_color(extension.risk_level(), t), 0.14),
                999.0,
            )
        } else {
            widgets::empty()
        },
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut actions = row![].spacing(6).align_y(Alignment::Center);
    if extension.enabled {
        actions = actions.push(widgets::quiet(
            "Disable",
            Message::ToggleExtension(index),
            t,
        ));
    } else {
        actions = actions.push(widgets::quiet("Enable", Message::ToggleExtension(index), t));
    }
    if trusted {
        actions = actions.push(widgets::quiet(
            "Move to sandbox",
            Message::UntrustExtension(index),
            t,
        ));
    } else {
        actions = actions.push(widgets::suggested(
            "Trust…",
            Message::TrustExtension(index),
            t,
        ));
    }
    actions = actions.push(widgets::quiet("Remove", Message::RemoveExtension(index), t));
    actions = actions.push(Space::new().width(Length::Fill));
    if trusted {
        actions = actions.push(
            text("Full access: UI, daemon code and patches run.")
                .size(10)
                .color(t.warning),
        );
    } else {
        actions = actions.push(
            text("Sandboxed: UI runs isolated, daemon code and patches do not run.")
                .size(10)
                .color(t.faint),
        );
    }

    let mut body = column![header, actions].spacing(5).width(Length::Fill);
    if !extension.description.trim().is_empty() {
        body = body.push(
            text(extension.description.clone())
                .size(11.5)
                .color(t.muted),
        );
    }
    if let Some(error) = &extension.error {
        body = body.push(text(error.clone()).size(11).color(t.danger));
    }
    if !extension.risk.findings.is_empty() {
        let mut findings = column![].spacing(2);
        for finding in extension.risk.findings.iter().take(4) {
            findings = findings.push(
                row![
                    text(finding.level.clone())
                        .size(10)
                        .color(risk_color(&finding.level, t)),
                    text(finding.message.clone()).size(10.5).color(t.muted),
                ]
                .spacing(5),
            );
        }
        body = body.push(findings);
    }
    container(body)
        .width(Length::Fill)
        .padding(Padding::from([9, 11]))
        .style(theme::container_style(
            t,
            Some(t.card),
            11.0,
            Some(theme::alpha(if trusted { t.warning } else { t.line }, 0.55)),
        ))
        .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let listing = &app.extensions;
    let mut cards: Vec<Element<'_, Message>> = Vec::new();
    if listing.restart_required {
        cards.push(
            container(
                row![
                    icons::icon(icons::TRIANGLE_ALERT, 13.0).color(t.warning),
                    text("A server patch needs a daemon restart to take effect.")
                        .size(11.5)
                        .color(t.warning),
                    Space::new().width(Length::Fill),
                    widgets::suggested("Restart daemon", Message::RestartDaemon, t),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 11]))
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.warning, 0.10)),
                9.0,
                None,
            ))
            .into(),
        );
    }
    if listing.extensions.is_empty() {
        cards.push(
            container(
                column![
                    icons::icon(icons::PUZZLE, 20.0).color(t.faint),
                    widgets::strong("No extensions installed", 13.0, t.ink),
                    text("Extensions add panels, tools, themes and patches. Every one starts sandboxed.")
                        .size(11.5)
                        .color(t.muted),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([24, 12]))
            .center_x(Length::Fill)
            .into(),
        );
    }
    for (index, extension) in listing.extensions.iter().enumerate() {
        cards.push(extension_card(app, index, extension, t));
    }
    let header = row![
        widgets::section_label(format!("Installed · {}", listing.extensions.len()), t),
        Space::new().width(Length::Fill),
        text(format!(
            "App {}{}",
            listing.app_version,
            if listing.server_patches_supported {
                " · server patches supported"
            } else {
                " · server patches unavailable"
            }
        ))
        .size(10.5)
        .color(t.faint),
        widgets::icon_button(icons::REFRESH_CW, 13.0, Message::ExtensionsRefresh, t),
    ]
    .align_y(Alignment::Center)
    .spacing(6);
    let body = column![
        header,
        container(scrollable(column(cards).spacing(6)).style(theme::scroll_style(t)))
            .height(Length::Fill),
        row![
            text(format!("Stored in {}", listing.dir))
                .size(10.5)
                .color(t.faint),
            Space::new().width(Length::Fill),
            widgets::outlined("Reload all", Message::ReloadExtensions, t),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(7)
    .height(Length::Fill);
    widgets::modal(
        t,
        900.0,
        640.0,
        "Extensions",
        "Sandboxed by default. Trust is your explicit choice.",
        body.into(),
    )
}
