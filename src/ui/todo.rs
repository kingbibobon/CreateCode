//! Compact todo card shown under the chat log.

use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme;
use crate::model::todos::{self, TodoStatus};
use crate::store::{App, Message};

pub fn card(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let progress = todos::progress(&app.todos);
    if progress.total == 0 {
        return Space::new().width(Length::Shrink).into();
    }
    let share = progress.done as f32 / progress.total as f32;
    let mut items = column![].spacing(3);
    for item in app.todos.iter().take(12) {
        let (glyph, color) = match item.status {
            TodoStatus::Completed => (icons::CIRCLE_CHECK, t.success),
            TodoStatus::InProgress => (icons::LOADER_CIRCLE, t.accent),
            TodoStatus::Pending => (icons::CIRCLE, t.faint),
        };
        let content =
            text(item.content.clone())
                .size(12)
                .color(if item.status == TodoStatus::Completed {
                    t.faint
                } else {
                    t.ink
                });
        items = items.push(
            row![icons::icon(glyph, 12.0).color(color), content]
                .spacing(6)
                .align_y(Alignment::Center),
        );
    }
    if app.todos.len() > 12 {
        items = items.push(
            text(format!("and {} more…", app.todos.len() - 12))
                .size(11)
                .color(t.faint),
        );
    }
    let header = row![
        icons::icon(icons::LIST_CHECKS, 14.0).color(t.accent),
        text(format!("Todo list · {}/{}", progress.done, progress.total))
            .size(12)
            .color(t.ink),
        Space::new().width(Length::Fill),
        text(format!("{}%", (share * 100.0).round() as u32))
            .size(11)
            .color(t.faint),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    container(column![header, super::widgets::bar(share, t), items].spacing(7))
        .width(Length::Fill)
        .padding(Padding::from([9, 11]))
        .style(theme::container_style(
            t,
            Some(t.card),
            11.0,
            Some(theme::alpha(t.line, 0.7)),
        ))
        .into()
}
