//! The command palette overlay.

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme;
use super::widgets;
use crate::store::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let Some(palette) = &app.palette else {
        return Space::new().width(Length::Shrink).into();
    };
    let matches = app.palette_matches();
    let mut items = column![].spacing(1).width(Length::Fill);
    if matches.is_empty() {
        items = items.push(
            container(text("No matching commands").size(12).color(t.faint))
                .padding(Padding::from([10, 12])),
        );
    }
    for (index, (label, action)) in matches.iter().enumerate() {
        let active = index == palette.index;
        let background = if active {
            theme::alpha(t.accent, if t.dark { 0.22 } else { 0.12 })
        } else {
            iced::Color::TRANSPARENT
        };
        items = items.push(
            button(
                row![
                    icons::icon(icons::COMMAND, 13.0).color(t.faint),
                    text((*label).to_string())
                        .size(13)
                        .color(if active { t.ink } else { t.muted }),
                    Space::new().width(Length::Fill),
                    text(action.hint().to_string()).size(10.5).color(t.faint),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(Message::PaletteRun(index))
            .padding(Padding::from([7, 9]))
            .width(Length::Fill)
            .style(theme::button_style(t, Some(background), t.ink, 9.0, None)),
        );
    }
    let card = container(
        column![
            container(
                row![
                    icons::icon(icons::SEARCH, 14.0).color(t.faint),
                    text_input("Search commands…", &palette.query)
                        .on_input(Message::PaletteQuery)
                        .padding(Padding::from([5, 6]))
                        .size(13)
                        .style(theme::text_input_style(t, t.popover, 8.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([3, 4]))
            .width(Length::Fill),
            widgets::divider(t),
            container(scrollable(items).style(theme::scroll_style(t)))
                .height(Length::Fixed(300.0))
                .padding(Padding::from(4)),
        ]
        .spacing(4),
    )
    .width(Length::Fixed(560.0))
    .padding(Padding::from(8))
    .style(theme::container_style(
        t,
        Some(t.popover),
        14.0,
        Some(theme::alpha(t.line, 0.9)),
    ));
    container(
        container(card)
            .center_x(Length::Fill)
            .padding(Padding::from([80, 20])),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::container_style(
        t,
        Some(theme::alpha(iced::Color::BLACK, 0.28)),
        0.0,
        None,
    ))
    .into()
}
