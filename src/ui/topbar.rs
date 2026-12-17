//! The 48px window headerbar: sidebar/new-chat on the left, the session title
//! in the middle, context meter and actions on the right.

use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::store::{App, ChatViewMode, Message, Modal, SettingsTab};

fn action_row<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let dark = theme::is_dark(app);
    let theme_glyph = if dark { icons::SUN } else { icons::MOON };
    row![
        widgets::icon_button(
            icons::FOLDER_OPEN,
            15.0,
            Message::OpenModal(Modal::Workspace),
            t
        ),
        widgets::icon_button(icons::SQUARE_TERMINAL, 15.0, Message::ToggleTerminal, t),
        widgets::icon_button(icons::ROCKET, 15.0, Message::OpenModal(Modal::Deploy), t),
        widgets::icon_button(icons::SEARCH, 15.0, Message::OpenPalette, t),
        widgets::icon_button(
            theme_glyph,
            15.0,
            Message::SetTheme((if dark { "light" } else { "dark" }).to_string()),
            t
        ),
        widgets::icon_button(
            icons::SETTINGS,
            15.0,
            Message::OpenSettings(SettingsTab::Models),
            t
        ),
    ]
    .spacing(1)
    .align_y(Alignment::Center)
    .into()
}

fn title_area<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let (title, subtitle) = match app.active() {
        Some(session) => {
            let subtitle = if app.running_session() == Some(session.id.as_str()) {
                "Working…".to_string()
            } else {
                let model = app.settings.model.clone();
                if model.trim().is_empty() {
                    crate::model::providers::provider_name(&app.settings.provider).to_string()
                } else {
                    format!(
                        "{} · {}",
                        crate::model::providers::provider_name(&app.settings.provider),
                        model
                    )
                }
            };
            (session.title_or_new().to_string(), subtitle)
        }
        None => (
            "CreateCode".to_string(),
            "Local-first coding agent".to_string(),
        ),
    };
    let body = iced::widget::column![
        text(title).size(13.5).color(t.ink).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::default()
        }),
        text(subtitle).size(12).color(t.muted),
    ]
    .spacing(0);
    container(body)
        .width(Length::Fill)
        .padding(Padding::from([0, 8]))
        .into()
}

fn context_meter<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    if !app.settings.show_token_estimate || app.active().is_none() {
        return widgets::empty();
    }
    let (used, limit, percent) = app.context();
    let color = if percent >= 85 {
        t.warning
    } else if percent >= 60 {
        t.accent
    } else {
        t.faint
    };
    iced::widget::tooltip(
        row![
            widgets::bar(used as f32 / limit.max(1) as f32, t),
            text(format!("{percent}%"))
                .size(10.5)
                .color(color)
                .font(iced::Font::MONOSPACE),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .width(Length::Fixed(96.0)),
        text(format!(
            "{} of {} tokens used",
            crate::model::conversation::format_tokens(used),
            crate::model::conversation::format_tokens(limit)
        ))
        .size(11),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let left = row![
        widgets::icon_button(icons::PANEL_LEFT, 15.0, Message::ToggleSidebar, t),
        widgets::icon_button(icons::SQUARE_PEN, 15.0, Message::NewChat, t),
    ]
    .spacing(1)
    .align_y(Alignment::Center);

    let view_mode = widgets::segmented(
        vec![
            (
                "Chat".to_string(),
                app.view == ChatViewMode::Chat,
                Message::ViewMode(ChatViewMode::Chat),
            ),
            (
                "Trajectory".to_string(),
                app.view == ChatViewMode::Trajectory,
                Message::ViewMode(ChatViewMode::Trajectory),
            ),
        ],
        t,
    );

    let right = row![context_meter(app, t), view_mode, action_row(app, t),]
        .spacing(6)
        .align_y(Alignment::Center);

    container(
        row![left, title_area(app, t), right]
            .align_y(Alignment::Center)
            .spacing(6)
            .width(Length::Fill),
    )
    .height(Length::Fixed(48.0))
    .width(Length::Fill)
    .padding(Padding::from([0, 10]))
    .style(theme::container_style(t, Some(t.headerbar), 0.0, None))
    .into()
}
