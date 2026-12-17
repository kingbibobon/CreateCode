//! Small shared building blocks: icons buttons, pills, fields, toggles,
//! segmented controls and the modal shell.

use super::icons;
use super::theme::{self, Tokens};
use crate::store::Message;
use iced::widget::{
    button, column, container, progress_bar, row, rule, text, text_input, toggler, Space,
};
use iced::{Alignment, Element, Font, Length, Padding};

pub fn empty<'a>() -> Element<'a, Message> {
    Space::new().width(Length::Shrink).into()
}

pub fn gap<'a>(width: f32) -> Element<'a, Message> {
    Space::new().width(Length::Fixed(width)).into()
}

pub fn vgap<'a>(height: f32) -> Element<'a, Message> {
    Space::new().height(Length::Fixed(height)).into()
}

pub fn icon_button<'a>(
    glyph: char,
    size: f32,
    message: Message,
    t: Tokens,
) -> Element<'a, Message> {
    button(icons::icon(glyph, size).color(t.muted))
        .on_press(message)
        .padding(Padding::from([5, 6]))
        .style(theme::icon_button_style(t))
        .into()
}

pub fn icon_button_tinted<'a>(
    glyph: char,
    size: f32,
    color: iced::Color,
    message: Message,
    t: Tokens,
) -> Element<'a, Message> {
    button(icons::icon(glyph, size).color(color))
        .on_press(message)
        .padding(Padding::from([5, 6]))
        .style(theme::icon_button_style(t))
        .into()
}

pub fn label<'a>(value: impl Into<String>, size: f32, color: iced::Color) -> Element<'a, Message> {
    text(value.into()).size(size).color(color).into()
}

pub fn strong<'a>(value: impl Into<String>, size: f32, color: iced::Color) -> Element<'a, Message> {
    text(value.into())
        .size(size)
        .color(color)
        .font(Font {
            weight: iced::font::Weight::Semibold,
            ..Font::default()
        })
        .into()
}

pub fn bold<'a>(value: impl Into<String>, size: f32, color: iced::Color) -> Element<'a, Message> {
    text(value.into())
        .size(size)
        .color(color)
        .font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::default()
        })
        .into()
}

pub fn mono<'a>(value: impl Into<String>, size: f32, color: iced::Color) -> Element<'a, Message> {
    text(value.into())
        .size(size)
        .color(color)
        .font(Font::MONOSPACE)
        .into()
}

pub fn section_label<'a>(value: impl Into<String>, t: Tokens) -> Element<'a, Message> {
    text(value.into())
        .size(11)
        .color(t.faint)
        .font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::default()
        })
        .into()
}

pub fn pill<'a>(
    value: impl Into<String>,
    fg: iced::Color,
    bg: iced::Color,
    radius: f32,
) -> Element<'a, Message> {
    container(text(value.into()).size(11).color(fg))
        .padding(Padding::from([2, 7]))
        .style(theme::container_style(
            theme::light(),
            Some(bg),
            radius,
            None,
        ))
        .into()
}

pub fn badge<'a>(value: impl Into<String>, t: Tokens) -> Element<'a, Message> {
    pill(value, t.muted, theme::alpha(t.ink, 0.07), 999.0)
}

pub fn suggested<'a>(
    value: impl Into<String>,
    message: Message,
    t: Tokens,
) -> Element<'a, Message> {
    button(text(value.into()).size(13).color(t.on_accent))
        .on_press(message)
        .padding(Padding::from([7, 13]))
        .style(theme::suggested_button(t))
        .into()
}

pub fn quiet<'a>(value: impl Into<String>, message: Message, t: Tokens) -> Element<'a, Message> {
    button(text(value.into()).size(13).color(t.ink))
        .on_press(message)
        .padding(Padding::from([6, 10]))
        .style(theme::quiet_button(t))
        .into()
}

pub fn outlined<'a>(value: impl Into<String>, message: Message, t: Tokens) -> Element<'a, Message> {
    button(text(value.into()).size(13).color(t.ink))
        .on_press(message)
        .padding(Padding::from([6, 11]))
        .style(theme::outlined_button(t))
        .into()
}

pub fn danger<'a>(value: impl Into<String>, message: Message, t: Tokens) -> Element<'a, Message> {
    button(text(value.into()).size(13).color(t.on_accent))
        .on_press(message)
        .padding(Padding::from([6, 11]))
        .style(theme::danger_button(t))
        .into()
}

pub fn link<'a>(value: impl Into<String>, message: Message, t: Tokens) -> Element<'a, Message> {
    button(text(value.into()).size(12).color(t.link))
        .on_press(message)
        .padding(Padding::from([3, 5]))
        .style(theme::button_style(t, None, t.link, 8.0, None))
        .into()
}

pub fn text_field<'a>(
    value: &'a str,
    placeholder: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_input)
        .padding(Padding::from([7, 10]))
        .size(13)
        .style(theme::text_input_style(t, t.card, 10.0))
        .into()
}

pub fn secret_field<'a>(
    value: &'a str,
    placeholder: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .secure(true)
        .on_input(on_input)
        .padding(Padding::from([7, 10]))
        .size(13)
        .style(theme::text_input_style(t, t.card, 10.0))
        .into()
}

pub fn search_field<'a>(
    value: &'a str,
    placeholder: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_input)
        .padding(Padding::from([7, 12]))
        .size(13)
        .style(theme::text_input_style(t, t.raised, 999.0))
        .into()
}

pub fn toggle<'a>(
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    toggler(value)
        .on_toggle(on_toggle)
        .size(22)
        .style(theme::toggler_style(t))
        .into()
}

pub fn toggle_row<'a>(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
    t: Tokens,
) -> Element<'a, Message> {
    let subtitle = subtitle.into();
    let text_side: Element<'a, Message> = if subtitle.is_empty() {
        strong(title, 13.0, t.ink)
    } else {
        column![
            strong(title, 13.0, t.ink),
            text(subtitle).size(12).color(t.muted),
        ]
        .spacing(2)
        .into()
    };
    container(
        row![
            text_side,
            Space::new().width(Length::Fill),
            toggle(value, on_toggle, t)
        ]
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([8, 2]))
    .width(Length::Fill)
    .into()
}

pub fn segmented<'a>(options: Vec<(String, bool, Message)>, t: Tokens) -> Element<'a, Message> {
    let mut children: Vec<Element<'a, Message>> = Vec::new();
    for (label, active, message) in options {
        let background = if active {
            t.card
        } else {
            iced::Color::TRANSPARENT
        };
        let color = if active { t.ink } else { t.muted };
        children.push(
            button(text(label).size(12).color(color))
                .on_press(message)
                .padding(Padding::from([3, 10]))
                .style(theme::button_style(t, Some(background), color, 999.0, None))
                .into(),
        );
    }
    container(row(children).spacing(2).align_y(Alignment::Center))
        .padding(3)
        .style(theme::container_style(t, Some(t.raised), 999.0, None))
        .into()
}

pub fn bar<'a>(value: f32, t: Tokens) -> Element<'a, Message> {
    progress_bar(0.0..=1.0, value.clamp(0.0, 1.0))
        .girth(6)
        .style(theme::progress_style(t))
        .into()
}

pub fn divider<'a>(t: Tokens) -> Element<'a, Message> {
    rule::horizontal(1.0).style(theme::rule_style(t)).into()
}

pub fn field_label<'a>(value: impl Into<String>, t: Tokens) -> Element<'a, Message> {
    text(value.into())
        .size(12)
        .color(t.muted)
        .font(Font {
            weight: iced::font::Weight::Semibold,
            ..Font::default()
        })
        .into()
}

pub fn stat_row<'a>(
    title: impl Into<String>,
    value: impl Into<String>,
    t: Tokens,
) -> Element<'a, Message> {
    container(
        row![
            text(title.into()).size(13).color(t.ink),
            Space::new().width(Length::Fill),
            text(value.into())
                .size(13)
                .color(t.ink)
                .font(Font::MONOSPACE),
        ]
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([9, 14]))
    .width(Length::Fill)
    .into()
}

pub fn modal<'a>(
    t: Tokens,
    width: f32,
    height: f32,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let subtitle = subtitle.into();
    let mut head = column![bold(title, 17.0, t.ink)].spacing(3);
    if !subtitle.is_empty() {
        head = head.push(text(subtitle).size(12).color(t.muted));
    }
    let header = row![
        head,
        Space::new().width(Length::Fill),
        icon_button(icons::CLOSE, 16.0, Message::CloseModal, t),
    ]
    .align_y(Alignment::Center);

    let panel = container(column![
        container(header)
            .padding(Padding::from([16, 18]))
            .width(Length::Fill),
        divider(t),
        container(body)
            .padding(Padding::from(16))
            .height(Length::Fill),
    ])
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .style(theme::container_style(
        t,
        Some(t.dialog),
        18.0,
        Some(t.line),
    ));

    container(
        container(panel)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(20)
    .style(theme::container_style(
        t,
        Some(theme::alpha(
            if t.dark {
                iced::Color::BLACK
            } else {
                iced::Color::BLACK
            },
            0.32,
        )),
        0.0,
        None,
    ))
    .into()
}

pub fn list_box<'a>(children: Vec<Element<'a, Message>>, t: Tokens) -> Element<'a, Message> {
    container(column(children).spacing(0).width(Length::Fill))
        .width(Length::Fill)
        .style(theme::container_style(
            t,
            Some(t.card),
            14.0,
            Some(theme::alpha(t.line, 0.7)),
        ))
        .into()
}

pub fn separator_row<'a>(t: Tokens) -> Element<'a, Message> {
    container(divider(t))
        .padding(Padding::from([0, 12]))
        .width(Length::Fill)
        .into()
}

pub fn scroll<'a>(content: Element<'a, Message>, t: Tokens) -> Element<'a, Message> {
    iced::widget::scrollable(content)
        .style(theme::scroll_style(t))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
