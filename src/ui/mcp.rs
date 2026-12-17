//! The MCP panel: servers, transports, OAuth and the JSON config editor.

use iced::widget::{column, container, row, scrollable, text, text_editor, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::McpServer;
use crate::store::{App, Message};

fn status_color(server: &McpServer, t: Tokens) -> iced::Color {
    match server.status.as_str() {
        "connected" => t.success,
        "needs_auth" => t.warning,
        "error" => t.danger,
        "connecting" | "reconnecting" => t.accent,
        _ => t.faint,
    }
}

fn server_card<'a>(_app: &App, server: &McpServer, t: Tokens) -> Element<'a, Message> {
    let color = status_color(server, t);
    let header = row![
        container(icons::icon(icons::PLUG, 13.0).color(color))
            .padding(5)
            .style(theme::container_style(
                t,
                Some(theme::alpha(color, 0.12)),
                8.0,
                None
            )),
        column![
            text(server.name.clone()).size(13).color(t.ink),
            text(format!(
                "{} · {} · {} tool{}",
                server.transport,
                if server.status.trim().is_empty() {
                    "idle"
                } else {
                    server.status.as_str()
                },
                server.tools.len(),
                if server.tools.len() == 1 { "" } else { "s" }
            ))
            .size(10.5)
            .color(t.faint),
        ]
        .spacing(1)
        .width(Length::Fill),
        widgets::toggle(
            server.enabled,
            {
                let id = server.id.clone();
                move |value| {
                    let _ = value;
                    Message::McpToggle(id.clone())
                }
            },
            t
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut actions = row![].spacing(6).align_y(Alignment::Center);
    if server.status == "needs_auth" {
        actions = actions.push(widgets::suggested(
            "Sign in",
            Message::McpAuthorize(server.id.clone()),
            t,
        ));
        if server
            .oauth
            .as_ref()
            .map(|oauth| oauth.authorized)
            .unwrap_or(false)
        {
            actions = actions.push(widgets::quiet(
                "Sign out",
                Message::McpLogout(server.id.clone()),
                t,
            ));
        }
    } else {
        if server.enabled {
            actions = actions.push(widgets::quiet(
                if server.status == "connected" {
                    "Reconnect"
                } else {
                    "Connect"
                },
                Message::McpConnect(server.id.clone()),
                t,
            ));
            if server.status == "connected" {
                actions = actions.push(widgets::quiet(
                    "Disconnect",
                    Message::McpDisconnect(server.id.clone()),
                    t,
                ));
            }
        }
    }
    actions = actions.push(Space::new().width(Length::Fill));
    if server.reconnecting {
        actions = actions.push(text("Reconnecting…").size(10.5).color(t.accent));
    }
    if !server.error.trim().is_empty() {
        actions = actions.push(text(server.error.clone()).size(10.5).color(t.danger));
    }

    let mut tools = column![].spacing(2).width(Length::Fill);
    for tool in server.tools.iter().take(20) {
        tools = tools.push(
            row![
                icons::icon(
                    if tool.read_only {
                        icons::EYE
                    } else {
                        icons::WRENCH
                    },
                    11.0
                )
                .color(t.faint),
                text(tool.name.clone()).size(11).color(t.ink),
                text(tool.description.clone())
                    .size(10.5)
                    .color(t.faint)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    container(
        column![header, actions, tools]
            .spacing(6)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(Padding::from([9, 11]))
    .style(theme::container_style(
        t,
        Some(t.card),
        11.0,
        Some(theme::alpha(
            if server.enabled { t.line } else { t.line },
            0.7,
        )),
    ))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let mut cards: Vec<Element<'_, Message>> = Vec::new();
    if app.mcp.is_empty() {
        cards.push(
            container(
                column![
                    icons::icon(icons::PLUG, 20.0).color(t.faint),
                    widgets::strong("No MCP servers yet", 13.0, t.ink),
                    text("Add servers as JSON below. Local (stdio), Streamable HTTP and SSE are supported.")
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
    for server in &app.mcp {
        cards.push(server_card(app, server, t));
    }

    let header = row![
        widgets::section_label(format!("Servers · {}", app.mcp.len()), t),
        Space::new().width(Length::Fill),
        widgets::icon_button(
            icons::REFRESH_CW,
            13.0,
            Message::OpenModal(crate::store::Modal::Mcp),
            t
        ),
    ]
    .align_y(Alignment::Center);

    let body = column![
        header,
        container(scrollable(column(cards).spacing(6)).style(theme::scroll_style(t)))
            .height(Length::Fixed(320.0)),
        widgets::divider(t),
        widgets::section_label("Configuration (JSON)", t),
        text_editor(&app.mcp_editor)
            .on_action(Message::McpEditorAction)
            .height(Length::Fixed(150.0))
            .padding(Padding::from(8))
            .size(11.5)
            .font(iced::Font::MONOSPACE)
            .style(theme::editor_style(t, t.card, 8.0)),
        row![
            Space::new().width(Length::Fill),
            widgets::outlined("Reload", Message::OpenModal(crate::store::Modal::Mcp), t),
            widgets::suggested("Save servers", Message::McpSave, t),
        ]
        .spacing(6),
    ]
    .spacing(7);

    widgets::modal(
        t,
        900.0,
        640.0,
        "MCP servers",
        "Model Context Protocol: local, HTTP and SSE connections.",
        body.into(),
    )
}
