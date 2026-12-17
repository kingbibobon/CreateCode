//! The `ask_question` overlay: one question at a time, options plus a free-text
//! field, with Back/Next/Submit and Dismiss.

use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme;
use super::widgets;
use crate::store::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let Some(state) = &app.question else {
        return Space::new().width(Length::Shrink).into();
    };
    let Some(question) = state.current() else {
        return Space::new().width(Length::Shrink).into();
    };
    let answer = &state.answers[state.index];
    let custom = state
        .custom
        .get(state.index)
        .map(String::as_str)
        .unwrap_or_default();
    let count = state.questions.len();

    let mut body = column![].spacing(8).width(Length::Fill);
    body = body.push(
        row![
            widgets::section_label(
                if question.header.trim().is_empty() {
                    format!("Question {} of {}", state.index + 1, count)
                } else {
                    question.header.clone()
                },
                t
            ),
            Space::new().width(Length::Fill),
            text(format!("{} / {}", state.index + 1, count))
                .size(11)
                .color(t.faint),
        ]
        .align_y(Alignment::Center),
    );
    body = body.push(widgets::bold(question.question.clone(), 16.0, t.ink));
    if question.multi_select {
        body = body.push(text("Choose one or more").size(11.5).color(t.faint));
    }

    for (index, option) in question.options.iter().enumerate() {
        let selected = answer.selected.iter().any(|label| label == &option.label);
        let background = if selected {
            theme::alpha(t.accent, if t.dark { 0.22 } else { 0.12 })
        } else {
            t.card
        };
        let border = if selected { t.accent } else { t.line };
        body = body.push(
            button(
                column![
                    row![
                        text(option.label.clone())
                            .size(13)
                            .color(if selected { t.accent } else { t.ink })
                            .font(iced::Font {
                                weight: iced::font::Weight::Semibold,
                                ..iced::Font::default()
                            }),
                        Space::new().width(Length::Fill),
                        if selected {
                            icons::icon(icons::CHECK, 13.0).color(t.accent).into()
                        } else {
                            widgets::empty()
                        },
                    ]
                    .align_y(Alignment::Center),
                    if option.description.trim().is_empty() {
                        widgets::empty()
                    } else {
                        text(option.description.clone())
                            .size(11.5)
                            .color(t.muted)
                            .into()
                    },
                ]
                .spacing(2),
            )
            .on_press(Message::QuestionToggle(index))
            .padding(Padding::from([8, 10]))
            .width(Length::Fill)
            .style(theme::button_style(
                t,
                Some(background),
                t.ink,
                10.0,
                Some(border),
            )),
        );
    }

    body = body.push(
        column![
            text("Or type your own answer").size(11).color(t.faint),
            text_input("Type an answer…", custom)
                .on_input(move |value| Message::QuestionCustom(state.index, value))
                .padding(Padding::from([7, 10]))
                .size(13)
                .style(theme::text_input_style(t, t.card, 10.0)),
        ]
        .spacing(4),
    );

    if !state.error.trim().is_empty() {
        body = body.push(text(state.error.clone()).size(11.5).color(t.danger));
    }

    let mut actions = row![].spacing(7).align_y(Alignment::Center);
    let last = state.index + 1 >= count;
    if last {
        actions = actions.push(widgets::suggested("Submit", Message::QuestionSubmit, t));
    } else {
        actions = actions.push(widgets::suggested("Next", Message::QuestionGo(1), t));
    }
    if state.index > 0 {
        actions = actions.push(widgets::quiet("Back", Message::QuestionGo(-1), t));
    }
    actions = actions.push(Space::new().width(Length::Fill));
    actions = actions.push(widgets::quiet("Skip", Message::QuestionDismiss, t));
    body = body.push(actions);

    let card = container(body)
        .width(Length::Fixed(480.0))
        .padding(Padding::from(18))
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
