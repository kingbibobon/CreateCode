//! Splash and boot-error screens.

use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme;
use super::widgets;
use crate::store::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let mark = container(icons::icon(icons::SPARKLES, 34.0).color(t.on_accent))
        .padding(22)
        .style(theme::container_style(t, Some(t.accent), 26.0, None));
    let body = column![
        mark,
        text("CreateCode").size(26).color(t.ink).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::default()
        }),
        text("Local-first coding agent").size(13).color(t.muted),
        Space::new().height(Length::Fixed(8.0)),
        row![
            icons::icon(icons::LOADER_CIRCLE, 13.0).color(t.faint),
            text("Starting the local daemon…").size(12).color(t.faint),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(8)
    .align_x(Alignment::Center);
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(theme::container_style(t, Some(t.canvas), 0.0, None))
        .into()
}

pub fn error_view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let detail = if app.boot_error.trim().is_empty() {
        "The app could not reach the local daemon on 127.0.0.1:4174.".to_string()
    } else {
        app.boot_error.clone()
    };
    let card = container(
        column![
            container(icons::icon(icons::TRIANGLE_ALERT, 22.0).color(t.danger))
                .padding(12)
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(t.danger, 0.12)),
                    14.0,
                    None
                )),
            widgets::bold("The local daemon is not answering", 17.0, t.ink),
            text(detail).size(12.5).color(t.muted),
            text("Start it in a terminal with `npm run daemon`, then retry.")
                .size(12)
                .color(t.faint),
            Space::new().height(Length::Fixed(4.0)),
            row![
                widgets::suggested("Retry", Message::RetryBoot, t),
                widgets::outlined(
                    "Settings",
                    Message::OpenSettings(crate::store::SettingsTab::About),
                    t
                ),
            ]
            .spacing(8),
        ]
        .spacing(8),
    )
    .width(Length::Fixed(460.0))
    .padding(Padding::from(22))
    .style(theme::container_style(
        t,
        Some(t.dialog),
        18.0,
        Some(t.line),
    ));
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(Padding::from(24))
        .style(theme::container_style(t, Some(t.canvas), 0.0, None))
        .into()
}
