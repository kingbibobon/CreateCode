//! The message composer: attachment chips, the text editor, model/effort/
//! permission controls, the context meter and the send/stop button.

use iced::widget::{button, column, container, pick_list, row, text, text_editor, Space};
use iced::{Alignment, Element, Font, Length, Padding};
use std::fmt;

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::{AgentMode, AttachmentKind};
use crate::store::{App, Message};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    label: String,
    id: String,
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

fn model_choices(app: &App) -> Vec<Choice> {
    app.model_options()
        .into_iter()
        .map(|model| {
            let label = if model.name.trim().is_empty() {
                model.id.clone()
            } else {
                model.name.clone()
            };
            Choice {
                label,
                id: model.id,
            }
        })
        .collect()
}

fn permission_choices() -> Vec<Choice> {
    crate::model::providers::PERMISSION_MODES
        .iter()
        .map(|(id, label, _)| Choice {
            label: (*label).to_string(),
            id: (*id).to_string(),
        })
        .collect()
}

fn attachment_row<'a>(app: &App, t: Tokens) -> Option<Element<'a, Message>> {
    if app.attachments.is_empty() {
        return None;
    }
    let mut chips: Vec<Element<'a, Message>> = Vec::new();
    for (index, attachment) in app.attachments.iter().enumerate() {
        let glyph = match attachment.kind {
            AttachmentKind::Image => icons::IMAGE,
            AttachmentKind::Text => icons::FILE_TEXT,
        };
        chips.push(
            container(
                row![
                    icons::icon(glyph, 12.0).color(t.link),
                    text(attachment.name.clone()).size(11).color(t.ink),
                    button(icons::icon(icons::CLOSE, 11.0).color(t.faint))
                        .on_press(Message::RemoveAttachment(index))
                        .padding(0)
                        .style(theme::quiet_button(t)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([3, 7]))
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.link, 0.10)),
                999.0,
                None,
            ))
            .into(),
        );
    }
    Some(row(chips).spacing(6).wrap().into())
}

fn controls<'a>(app: &App, t: Tokens, welcome: bool) -> Element<'a, Message> {
    let models = model_choices(app);
    let selected_model = models
        .iter()
        .find(|choice| choice.id == app.settings.model)
        .cloned();
    let model_picker = pick_list(models, selected_model, |choice: Choice| {
        Message::SetModel(choice.id)
    })
    .text_size(12)
    .padding(Padding::from([4, 8]))
    .width(Length::Fixed(190.0))
    .style(theme::pick_style(t))
    .menu_style(theme::menu_style(t));

    let efforts = crate::model::providers::effort_options(app.active_model());
    let effort_picker = if efforts.is_empty() {
        widgets::empty()
    } else {
        let selected = efforts
            .iter()
            .find(|value| **value == app.settings.effort)
            .cloned();
        pick_list(efforts, selected, Message::SetEffort)
            .text_size(12)
            .padding(Padding::from([4, 8]))
            .width(Length::Fixed(104.0))
            .style(theme::pick_style(t))
            .menu_style(theme::menu_style(t))
            .into()
    };

    let current_permission = crate::model::providers::permission_mode(&app.settings.tools);
    let permissions = permission_choices();
    let selected_permission = permissions
        .iter()
        .find(|choice| choice.id == current_permission)
        .cloned();
    let permission_picker = pick_list(permissions, selected_permission, |choice: Choice| {
        Message::SetPermission(choice.id)
    })
    .text_size(12)
    .padding(Padding::from([4, 8]))
    .width(Length::Fixed(116.0))
    .style(theme::pick_style(t))
    .menu_style(theme::menu_style(t));

    let mode = widgets::segmented(
        vec![
            (
                "Build".to_string(),
                app.settings.mode == AgentMode::Build,
                Message::SetMode(AgentMode::Build),
            ),
            (
                "Plan".to_string(),
                app.settings.mode == AgentMode::Plan,
                Message::SetMode(AgentMode::Plan),
            ),
        ],
        t,
    );

    let mut left = row![
        button(icons::icon(icons::PLUS, 15.0).color(t.muted))
            .on_press(Message::AttachFile)
            .padding(Padding::from([4, 6]))
            .style(theme::icon_button_style(t)),
        model_picker,
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    if !welcome {
        left = left.push(effort_picker).push(permission_picker).push(mode);
    }

    let (used, limit, percent) = app.context();
    let streaming = app.is_streaming();
    let can_send = !app.composer_empty || !app.attachments.is_empty();

    let mut right = row![].spacing(8).align_y(Alignment::Center);
    if app.settings.show_token_estimate && limit > 0 {
        right = right.push(iced::widget::tooltip(
            row![
                text(format!(
                    "{} / {}",
                    crate::model::conversation::format_tokens(used),
                    crate::model::conversation::format_tokens(limit)
                ))
                .size(11)
                .color(if percent >= 85 { t.warning } else { t.faint }),
                widgets::bar(used as f32 / limit as f32, t),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(format!("{percent}% of the context window")).size(11),
            iced::widget::tooltip::Position::Top,
        ));
    }

    let send_glyph = if streaming {
        icons::SQUARE
    } else {
        icons::SEND
    };
    let send_message = if streaming {
        Message::Stop
    } else {
        Message::Send
    };
    let send_button = if streaming || can_send {
        button(icons::icon(send_glyph, 15.0).color(t.on_accent))
            .on_press(send_message)
            .padding(Padding::from([7, 8]))
            .style(theme::button_style(
                t,
                Some(t.accent),
                t.on_accent,
                999.0,
                None,
            ))
    } else {
        button(icons::icon(send_glyph, 15.0).color(t.on_accent))
            .padding(Padding::from([7, 8]))
            .style(theme::button_style(
                t,
                Some(theme::alpha(t.accent, 0.45)),
                t.on_accent,
                999.0,
                None,
            ))
    };
    right = right.push(send_button);

    row![left, Space::new().width(Length::Fill), right]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

pub fn view<'a>(app: &'a App, welcome: bool) -> Element<'a, Message> {
    let t = theme::tokens(app);
    let placeholder = if app.configured() {
        "How can I help you today?"
    } else {
        "Add a provider key to start"
    };

    let editor = text_editor(&app.composer)
        .placeholder(placeholder)
        .on_action(Message::ComposerAction)
        .padding(Padding::from([2, 2]))
        .size(14)
        .min_height(if welcome { 46.0 } else { 40.0 })
        .max_height(180.0)
        .height(Length::Shrink)
        .style(theme::editor_style(t, t.card, 12.0));

    let mut body = column![].spacing(6).width(Length::Fill);
    if let Some(chips) = attachment_row(app, t) {
        body = body.push(chips);
    }
    body = body.push(editor);
    body = body.push(controls(app, t, welcome));

    container(body)
        .width(Length::Fill)
        .padding(Padding::from([9, 10]))
        .style(theme::container_style(
            t,
            Some(t.card),
            18.0,
            Some(theme::alpha(t.line, 0.9)),
        ))
        .into()
}

#[allow(dead_code)]
fn hint(app: &App) -> Element<'static, Message> {
    let t = theme::tokens(app);
    let font = Font {
        weight: iced::font::Weight::Semibold,
        ..Font::default()
    };
    text("Enter sends · Shift+Enter adds a line".to_string())
        .size(11)
        .color(t.faint)
        .font(font)
        .into()
}
