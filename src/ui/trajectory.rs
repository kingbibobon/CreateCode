//! The trajectory view: one compact row per stored message.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::{Message as ChatMessage, ToolRunStatus};
use crate::store::{App, Message};

fn time_of(timestamp: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(timestamp)
        .single()
        .map(|value| value.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn preview(value: &str) -> String {
    let clean: String = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > 180 {
        clean.chars().take(179).collect::<String>() + "…"
    } else {
        clean
    }
}

fn row_shell<'a>(
    glyph: char,
    color: iced::Color,
    title: String,
    time: String,
    body: String,
    t: Tokens,
) -> Element<'a, Message> {
    container(
        row![
            container(icons::icon(glyph, 13.0).color(color))
                .padding(6)
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(color, 0.12)),
                    999.0,
                    None
                )),
            column![
                row![
                    text(title).size(12.5).color(t.ink).font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..iced::Font::default()
                    }),
                    Space::new().width(Length::Fill),
                    text(time).size(10.5).color(t.faint),
                ]
                .align_y(Alignment::Center),
                if body.is_empty() {
                    widgets::empty()
                } else {
                    text(body)
                        .size(11.5)
                        .color(t.muted)
                        .width(Length::Fill)
                        .into()
                },
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Start),
    )
    .width(Length::Fill)
    .padding(Padding::from([7, 9]))
    .style(theme::container_style(
        t,
        Some(t.card),
        10.0,
        Some(theme::alpha(t.line, 0.6)),
    ))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let Some(session) = app.active() else {
        return empty(t);
    };
    if session.messages.is_empty() {
        return empty(t);
    }
    let mut body = column![].spacing(6).width(Length::Fill);
    for message in &session.messages {
        let element = match message {
            ChatMessage::User { data } => row_shell(
                icons::USER,
                t.link,
                "You".to_string(),
                time_of(data.created_at),
                preview(&data.content),
                t,
            ),
            ChatMessage::Assistant { data } => {
                if data.compaction.is_some() {
                    row_shell(
                        icons::ARCHIVE,
                        t.faint,
                        "Compaction".to_string(),
                        time_of(data.created_at),
                        preview(&data.content),
                        t,
                    )
                } else {
                    let title = data
                        .model
                        .clone()
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or_else(|| "Assistant".to_string());
                    let mut body = preview(&data.content);
                    if body.is_empty() {
                        body = preview(&data.reasoning);
                    }
                    row_shell(
                        icons::BOT,
                        t.accent,
                        title,
                        time_of(data.created_at),
                        body,
                        t,
                    )
                }
            }
            ChatMessage::Tool { data } => {
                let status = match data.status {
                    ToolRunStatus::Running => "Running",
                    ToolRunStatus::Awaiting => "Needs approval",
                    ToolRunStatus::Done => "Done",
                    ToolRunStatus::Error => "Failed",
                    ToolRunStatus::Denied => "Denied",
                };
                let color = match data.status {
                    ToolRunStatus::Running => t.accent,
                    ToolRunStatus::Awaiting => t.warning,
                    ToolRunStatus::Done => t.success,
                    ToolRunStatus::Error | ToolRunStatus::Denied => t.danger,
                };
                let mut summary = data.result.as_deref().map(preview).unwrap_or_default();
                if summary.is_empty() {
                    summary = status.to_string();
                } else {
                    summary = format!("{status} · {summary}");
                }
                row_shell(
                    icons::WRENCH,
                    color,
                    crate::model::toolmeta::label(&data.call.name),
                    time_of(data.created_at),
                    summary,
                    t,
                )
            }
        };
        body = body.push(element);
    }
    let header = row![
        widgets::bold("Trajectory", 15.0, t.ink),
        Space::new().width(Length::Fill),
        text(format!("{} messages", session.messages.len()))
            .size(11.5)
            .color(t.faint),
    ]
    .align_y(Alignment::Center);
    let content = column![header, body].spacing(10).width(Length::Fill);
    let inner = container(content).width(Length::Fill).max_width(886.0);
    scrollable(
        container(inner)
            .width(Length::Fill)
            .padding(Padding::from([16, 18]))
            .center_x(Length::Fill),
    )
    .style(theme::scroll_style(t))
    .height(Length::Fill)
    .into()
}

fn empty<'a>(t: Tokens) -> Element<'a, Message> {
    container(
        column![
            icons::icon(icons::ACTIVITY, 22.0).color(t.faint),
            widgets::strong("Nothing to trace yet", 14.0, t.ink),
            text("Send a message and every step will appear here.")
                .size(12)
                .color(t.muted),
        ]
        .spacing(5)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}
