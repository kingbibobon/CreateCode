//! The file preview/editor modal used by the workspace tree.

use iced::widget::{column, container, row, text, text_editor, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme;
use super::widgets;
use crate::store::{App, Message};

fn format_bytes(value: u64) -> String {
    if value >= 1_048_576 {
        format!("{:.1} MB", value as f64 / 1_048_576.0)
    } else if value >= 1024 {
        format!("{:.1} kB", value as f64 / 1024.0)
    } else {
        format!("{value} B")
    }
}

fn file_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or("File")
        .to_string()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let state = &app.preview;
    let mut body = column![]
        .spacing(7)
        .height(Length::Fill)
        .width(Length::Fill);

    let mut meta = row![
        icons::icon(icons::FILE_TEXT, 13.0).color(t.muted),
        text(state.path.clone())
            .size(11.5)
            .color(t.muted)
            .font(iced::Font::MONOSPACE),
        Space::new().width(Length::Fill),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    if let Some(file) = &state.file {
        meta = meta.push(text(format_bytes(file.size)).size(10.5).color(t.faint));
        if file.truncated {
            meta = meta.push(text("truncated").size(10.5).color(t.warning));
        }
    }
    if state.dirty {
        meta = meta.push(text("● unsaved").size(10.5).color(t.warning));
    }
    body = body.push(meta);

    if !state.error.trim().is_empty() {
        body = body.push(text(state.error.clone()).size(11.5).color(t.danger));
    }
    if state.loading {
        body = body.push(text("Loading…").size(12).color(t.faint));
    } else if let Some(file) = &state.file {
        if file.binary {
            body = body.push(
                container(
                    column![
                        icons::icon(icons::FILE, 20.0).color(t.faint),
                        text("Binary file — preview is not available.")
                            .size(12)
                            .color(t.muted),
                    ]
                    .spacing(5)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
            );
        } else {
            body = body.push(
                text_editor(&state.editor)
                    .on_action(Message::PreviewAction)
                    .height(Length::Fill)
                    .padding(Padding::from(8))
                    .size(12)
                    .font(iced::Font::MONOSPACE)
                    .style(theme::editor_style(t, t.card, 9.0)),
            );
        }
    } else {
        body = body.push(
            text("Choose a file in the workspace tree to preview it.")
                .size(12)
                .color(t.faint),
        );
    }

    body = body.push(
        row![
            text("Edits are written to the workspace folder only when you save.")
                .size(10.5)
                .color(t.faint),
            Space::new().width(Length::Fill),
            widgets::outlined(
                "Refresh",
                Message::SelectWorkspaceEntry(state.path.clone()),
                t
            ),
            widgets::suggested("Save file", Message::SaveFile, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );

    widgets::modal(
        t,
        980.0,
        680.0,
        file_name(&state.path),
        state.path.clone(),
        body.into(),
    )
}
