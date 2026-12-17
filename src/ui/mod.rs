//! The Iced view tree.
//!
//! `mod.rs` owns the window, the loading/error states and the overlay stack;
//! every other module renders one part of the original Adwaita surface.

pub mod chat;
pub mod composer;
pub mod deploy;
pub mod extensions;
pub mod home;
pub mod icons;
pub mod mcp;
pub mod palette;
pub mod preview;
pub mod question;
pub mod settings;
pub mod sidebar;
pub mod splash;
pub mod terminal;
pub mod theme;
pub mod todo;
pub mod topbar;
pub mod trajectory;
pub mod widgets;
pub mod workspace;

pub use crate::store::{App, Boot, Message};

use iced::widget::{column, container, row, stack, Space};
use iced::{Alignment, Element, Length, Padding};

/// Start the desktop application.
pub fn run() -> iced::Result {
    iced::application(App::new, App::update, view)
        .title(|_: &App| "CreateCode".to_string())
        .theme(|app: &App| app.theme())
        .subscription(|app: &App| app.subscription())
        .font(iced_fonts::LUCIDE_FONT_BYTES)
        .window(iced::window::Settings {
            size: iced::Size::new(1120.0, 780.0),
            min_size: Some(iced::Size::new(880.0, 580.0)),
            ..Default::default()
        })
        .antialiasing(true)
        .run()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let body = match app.boot {
        Boot::Splash => splash::view(app),
        Boot::Error => splash::error_view(app),
        Boot::Ready => main_window(app),
    };

    let mut layers: Vec<Element<'_, Message>> = vec![body];
    if app.boot == Boot::Ready {
        if let Some(modal) = app.modal {
            let overlay = match modal {
                crate::store::Modal::Settings => settings::view(app),
                crate::store::Modal::Workspace => workspace::view(app),
                crate::store::Modal::Mcp => mcp::view(app),
                crate::store::Modal::Extensions => extensions::view(app),
                crate::store::Modal::Deploy => deploy::view(app),
                crate::store::Modal::Preview => preview::view(app),
            };
            layers.push(overlay);
        }
        if app.palette.is_some() {
            layers.push(palette::view(app));
        }
        if app.question.is_some() {
            layers.push(question::view(app));
        }
        if app.confirm.is_some() {
            layers.push(confirm_view(app));
        }
        if !app.toasts.is_empty() {
            layers.push(toasts_view(app));
        }
    }
    stack(layers).into()
}

fn main_window(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let sidebar: Element<'_, Message> = if app.sidebar_collapsed {
        Space::new().width(Length::Shrink).into()
    } else {
        sidebar::view(app)
    };
    let mut center = column![topbar::view(app), chat::view(app)].height(Length::Fill);
    if app.terminal.open {
        center = center.push(terminal::view(app));
    }
    let main = container(center)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::container_style(t, Some(t.canvas), 0.0, None));
    row![sidebar, main]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn confirm_view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let Some(state) = &app.confirm else {
        return Space::new().width(Length::Shrink).into();
    };
    let tone = match state.tone {
        crate::store::ToastTone::Danger => t.danger,
        crate::store::ToastTone::Warning => t.warning,
        crate::store::ToastTone::Success => t.success,
        crate::store::ToastTone::Info => t.accent,
    };
    let card = container(
        column![
            widgets::bold(state.title.clone(), 16.0, t.ink),
            iced::widget::text(state.body.clone())
                .size(13)
                .color(t.muted),
            Space::new().height(Length::Fixed(4.0)),
            row![
                Space::new().width(Length::Fill),
                widgets::quiet("Cancel", Message::CancelConfirm, t),
                iced::widget::button(
                    iced::widget::text(state.confirm.clone())
                        .size(13)
                        .color(t.on_accent)
                )
                .on_press(Message::Confirm(state.action))
                .padding(Padding::from([7, 13]))
                .style(theme::button_style(t, Some(tone), t.on_accent, 10.0, None)),
            ]
            .spacing(8),
        ]
        .spacing(8),
    )
    .width(Length::Fixed(420.0))
    .padding(Padding::from(20))
    .style(theme::container_style(
        t,
        Some(t.dialog),
        16.0,
        Some(t.line),
    ));

    container(
        container(card)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(20)
    .style(theme::container_style(
        t,
        Some(theme::alpha(iced::Color::BLACK, 0.32)),
        0.0,
        None,
    ))
    .into()
}

fn toasts_view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let mut column = column![].spacing(6).align_x(Alignment::End);
    for toast in app.toasts.iter().rev().take(4) {
        let color = match toast.tone {
            crate::store::ToastTone::Info => t.accent,
            crate::store::ToastTone::Success => t.success,
            crate::store::ToastTone::Warning => t.warning,
            crate::store::ToastTone::Danger => t.danger,
        };
        column = column.push(
            iced::widget::button(
                row![
                    container(Space::new().width(8).height(8)).style(theme::container_style(
                        t,
                        Some(color),
                        999.0,
                        None
                    )),
                    iced::widget::text(toast.text.clone()).size(12).color(t.ink),
                    icons::icon(icons::CLOSE, 12.0).color(t.faint),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::DismissToast(toast.id))
            .padding(Padding::from([8, 12]))
            .style(theme::button_style(
                t,
                Some(t.popover),
                t.ink,
                10.0,
                Some(theme::alpha(t.line, 0.8)),
            )),
        );
    }
    container(column)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([56, 18]))
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .into()
}
