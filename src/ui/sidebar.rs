//! The 256px sidebar: brand, new chat, search, panel shortcuts, workspaces
//! with their conversations, and the profile footer.

use chrono::TimeZone;
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::{now_ms, ChatSession};
use crate::store::{App, Message, Modal, SettingsTab};

fn relative_time(timestamp: i64, now: i64) -> String {
    let seconds = ((now - timestamp) as f64 / 1000.0).round() as i64;
    if seconds < 60 {
        "now".into()
    } else if seconds < 3_600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h", seconds / 3_600)
    } else if seconds < 604_800 {
        format!("{}d", seconds / 86_400)
    } else {
        use chrono::Local;
        Local
            .timestamp_millis_opt(timestamp)
            .single()
            .map(|date| date.format("%b %-d").to_string())
            .unwrap_or_default()
    }
}

fn header<'a>(_app: &App, t: Tokens) -> Element<'a, Message> {
    row![
        container(icons::icon(icons::SPARKLES, 15.0).color(t.on_accent))
            .padding(6)
            .style(theme::container_style(t, Some(t.accent), 9.0, None)),
        widgets::bold("CreateCode", 14.0, t.ink),
        Space::new().width(Length::Fill),
        widgets::icon_button(icons::PANEL_LEFT, 15.0, Message::ToggleSidebar, t),
    ]
    .align_y(Alignment::Center)
    .spacing(8)
    .padding(Padding::from([8, 10]))
    .into()
}

fn new_chat<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let streaming = app.is_streaming();
    let label = if streaming { "New chat" } else { "New chat" };
    button(
        row![
            icons::icon(icons::SQUARE_PEN, 14.0).color(t.on_accent),
            text(label).size(13).color(t.on_accent),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(Message::NewChat)
    .padding(Padding::from([8, 12]))
    .width(Length::Fill)
    .style(theme::button_style(
        t,
        Some(t.accent),
        t.on_accent,
        11.0,
        None,
    ))
    .into()
}

fn nav_row<'a>(
    glyph: char,
    label: &str,
    message: Message,
    active: bool,
    t: Tokens,
) -> Element<'a, Message> {
    let color = if active { t.ink } else { t.muted };
    button(
        row![
            icons::icon(glyph, 14.0).color(color),
            text(label.to_string()).size(13).color(color),
            Space::new().width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .padding(Padding::from([6, 9]))
    .width(Length::Fill)
    .style(theme::button_style(
        t,
        if active {
            Some(theme::alpha(t.ink, 0.08))
        } else {
            None
        },
        color,
        9.0,
        None,
    ))
    .into()
}

fn chat_row<'a>(index: usize, session: &ChatSession, now: i64, t: Tokens) -> Element<'a, Message> {
    row![
        button(
            column![
                text(session.title_or_new().to_string())
                    .size(12.5)
                    .color(t.ink)
                    .width(Length::Fill),
                text(format!(
                    "{} · {} turn{}",
                    relative_time(session.updated_at, now),
                    session.turns(),
                    if session.turns() == 1 { "" } else { "s" }
                ))
                .size(10.5)
                .color(t.faint),
            ]
            .spacing(1)
            .width(Length::Fill),
        )
        .on_press(Message::SelectChat(index))
        .padding(Padding::from([5, 8]))
        .width(Length::Fill)
        .style(theme::button_style(t, None, t.ink, 8.0, None)),
        button(icons::icon(icons::TRASH_2, 12.0).color(t.faint))
            .on_press(Message::DeleteChat(index))
            .padding(Padding::from([4, 3]))
            .style(theme::icon_button_style(t)),
    ]
    .align_y(Alignment::Center)
    .spacing(2)
    .width(Length::Fill)
    .into()
}

fn workspace_row<'a>(
    app: &App,
    index: usize,
    record: &crate::model::types::WorkspaceRecord,
    t: Tokens,
) -> Element<'a, Message> {
    let active = !record.path.is_empty() && record.path == app.workspace.root;
    let expanded = app.expanded.contains(&record.path);
    let name = if record.name.trim().is_empty() {
        record
            .path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&record.path)
            .to_string()
    } else {
        record.name.clone()
    };
    let color = if active { t.ink } else { t.muted };
    let chevron = if expanded {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    row![
        button(icons::icon(chevron, 12.0).color(t.faint))
            .on_press(Message::ToggleExpand(record.path.clone()))
            .padding(Padding::from([4, 2]))
            .style(theme::icon_button_style(t)),
        button(
            row![
                icons::icon(icons::FOLDER, 14.0).color(color),
                text(name).size(12.5).color(color).width(Length::Fill),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::OpenWorkspace(record.path.clone()))
        .padding(Padding::from([4, 5]))
        .width(Length::Fill)
        .style(theme::button_style(
            t,
            if active {
                Some(theme::alpha(t.ink, 0.06))
            } else {
                None
            },
            color,
            8.0,
            None,
        )),
        button(icons::icon(icons::CLOSE, 11.0).color(t.faint))
            .on_press(Message::RemoveWorkspace(index))
            .padding(Padding::from([4, 3]))
            .style(theme::icon_button_style(t)),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn workspace_section<'a>(app: &App, t: Tokens, now: i64) -> Element<'a, Message> {
    let mut body = column![row![
        widgets::section_label("Workspaces", t),
        Space::new().width(Length::Fill),
        widgets::icon_button(
            icons::FOLDER_PLUS,
            13.0,
            Message::OpenModal(Modal::Workspace),
            t
        ),
    ]
    .align_y(Alignment::Center)
    .padding(Padding::from([0, 3])),]
    .spacing(3)
    .width(Length::Fill);

    if app.workspace.workspaces.is_empty() {
        body = body.push(
            container(
                column![
                    text("Open a project folder").size(12).color(t.muted),
                    text("CreateCode works inside a folder you choose.")
                        .size(11)
                        .color(t.faint),
                ]
                .spacing(2),
            )
            .padding(Padding::from([6, 9])),
        );
    } else {
        for (index, record) in app.workspace.workspaces.iter().enumerate() {
            body = body.push(workspace_row(app, index, record, t));
            if app.expanded.contains(&record.path) {
                let chats: Vec<(usize, &ChatSession)> = app
                    .filtered_chats()
                    .into_iter()
                    .filter(|(_, session)| {
                        session
                            .workspace
                            .as_deref()
                            .map(|path| path == record.path)
                            .unwrap_or(false)
                    })
                    .collect();
                if chats.is_empty() {
                    body = body.push(
                        text("No chats yet".to_string())
                            .size(11)
                            .color(t.faint)
                            .width(Length::Fill),
                    );
                } else {
                    for (chat_index, session) in chats {
                        body = body.push(chat_row(chat_index, session, now, t));
                    }
                }
            }
        }
    }

    let unfiled: Vec<(usize, &ChatSession)> = app
        .filtered_chats()
        .into_iter()
        .filter(|(_, session)| {
            session
                .workspace
                .as_deref()
                .map(|path| path.trim().is_empty())
                .unwrap_or(true)
        })
        .collect();
    if app.workspace.workspaces.is_empty() {
        body = body.push(
            row![
                widgets::section_label("Chats", t),
                Space::new().width(Length::Fill),
            ]
            .padding(Padding::from([8, 3])),
        );
        if unfiled.is_empty() {
            body = body.push(
                container(text("No chats yet").size(11).color(t.faint))
                    .padding(Padding::from([2, 9])),
            );
        } else {
            for (chat_index, session) in unfiled {
                body = body.push(chat_row(chat_index, session, now, t));
            }
        }
    }

    body.into()
}

fn footer<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let provider = crate::model::providers::provider_name(&app.settings.provider);
    let subtitle = if app.configured() {
        format!("{provider} · local")
    } else {
        "Add a provider key".to_string()
    };
    let settings_glyph = if app.modal == Some(Modal::Settings) {
        icons::SETTINGS_2
    } else {
        icons::SETTINGS
    };
    container(
        row![
            container(icons::icon(icons::USER, 14.0).color(t.muted))
                .padding(6)
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(t.ink, 0.08)),
                    999.0,
                    None
                )),
            column![
                text("You").size(12).color(t.ink),
                text(subtitle).size(10.5).color(t.faint),
            ]
            .spacing(0),
            Space::new().width(Length::Fill),
            widgets::icon_button(
                settings_glyph,
                14.0,
                Message::OpenSettings(SettingsTab::Models),
                t
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([7, 10]))
    .width(Length::Fill)
    .style(theme::container_style(t, Some(t.sidebar2), 0.0, None))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let now = now_ms();

    let active = app.modal;

    let middle = column![
        widgets::search_field(
            &app.search,
            "Search conversations",
            Message::SearchChanged,
            t
        ),
        widgets::vgap(4.0),
        nav_row(
            icons::SPARKLES,
            "Skills",
            Message::OpenSettings(SettingsTab::Tools),
            false,
            t
        ),
        nav_row(
            icons::PUZZLE,
            "Extensions",
            Message::OpenModal(Modal::Extensions),
            active == Some(Modal::Extensions),
            t
        ),
        nav_row(
            icons::PLUG,
            "MCP",
            Message::OpenModal(Modal::Mcp),
            active == Some(Modal::Mcp),
            t
        ),
        nav_row(
            icons::ROCKET,
            "Deploy",
            Message::OpenModal(Modal::Deploy),
            active == Some(Modal::Deploy),
            t
        ),
        widgets::vgap(6.0),
        workspace_section(app, t, now),
    ]
    .spacing(2)
    .padding(Padding::from([0, 8]));

    let body = column![
        header(app, t),
        container(new_chat(app, t)).padding(Padding::from([4, 10])),
        container(middle)
            .padding(Padding::from([4, 0]))
            .height(Length::Fill),
        footer(app, t),
    ]
    .height(Length::Fill)
    .width(Length::Fill);

    container(scrollable(body).style(theme::scroll_style(t)))
        .width(Length::Fixed(256.0))
        .height(Length::Fill)
        .style(theme::container_style(t, Some(t.sidebar), 0.0, None))
        .into()
}
