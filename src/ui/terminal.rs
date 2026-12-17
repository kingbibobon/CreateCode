//! The docked terminal: ANSI-coloured output, a prompt and stop/clear.

use iced::widget::text::{Rich, Span};
use iced::widget::{column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Font, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::store::{App, Message};

fn ansi_line<'a>(line: &crate::model::ansi::AnsiLine, t: Tokens) -> Element<'a, Message> {
    let spans: Vec<Span<'static, String, Font>> = line
        .spans
        .iter()
        .map(|span| {
            let color = span
                .style
                .fg
                .map(|fg| theme::ansi_color(t, fg))
                .unwrap_or(t.ink);
            let color = if span.style.dim {
                theme::alpha(color, 0.7)
            } else {
                color
            };
            let font = Font {
                weight: if span.style.bold {
                    iced::font::Weight::Bold
                } else {
                    iced::font::Weight::Normal
                },
                style: if span.style.italic {
                    iced::font::Style::Italic
                } else {
                    iced::font::Style::Normal
                },
                ..Font::MONOSPACE
            };
            Span::new(span.text.clone())
                .size(11.5)
                .color(color)
                .font(font)
                .underline(span.style.underline)
        })
        .collect();
    Rich::with_spans(spans)
        .size(11.5)
        .font(Font::MONOSPACE)
        .on_link_click(|url: String| Message::OpenLink(url))
        .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let state = &app.terminal;
    let running = state.running.is_some();

    let header = row![
        icons::icon(icons::SQUARE_TERMINAL, 13.0).color(t.muted),
        text("Terminal").size(12).color(t.ink),
        text(state.cwd.clone()).size(10.5).color(t.faint),
        Space::new().width(Length::Fill),
        if running {
            text("Running…").size(10.5).color(t.accent).into()
        } else {
            widgets::empty()
        },
        if let Some((code, _)) = &state.exit {
            text(format!("exit {code}"))
                .size(10.5)
                .color(if *code == 0 { t.success } else { t.danger })
                .into()
        } else {
            widgets::empty()
        },
        widgets::icon_button(icons::TRASH_2, 12.0, Message::TerminalClear, t),
        if running {
            widgets::icon_button(icons::SQUARE, 12.0, Message::TerminalStop, t)
        } else {
            widgets::empty()
        },
        widgets::icon_button(icons::CLOSE, 13.0, Message::ToggleTerminal, t),
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    let mut lines: Vec<Element<'_, Message>> = Vec::new();
    if state.output.is_empty() {
        lines.push(
            container(
                text("Commands run in the open workspace. Ctrl+J toggles this panel.")
                    .size(11)
                    .color(t.faint),
            )
            .padding(Padding::from([6, 2]))
            .into(),
        );
    }
    for line in state.output.iter().rev().take(400).rev() {
        lines.push(ansi_line(line, t));
    }
    let output = container(
        scrollable(column(lines).spacing(0).width(Length::Fill))
            .style(theme::scroll_style(t))
            .height(Length::Fixed(150.0))
            .anchor_bottom(),
    )
    .width(Length::Fill)
    .padding(Padding::from([6, 8]))
    .style(theme::container_style(t, Some(t.card), 8.0, None));

    let input = row![
        text("$").size(12).color(t.success).font(Font::MONOSPACE),
        text_input("Run a command…", &state.input)
            .on_input(Message::TerminalInputChanged)
            .on_submit(Message::TerminalRun)
            .padding(Padding::from([4, 6]))
            .size(12)
            .style(theme::text_input_style(t, t.raised, 6.0)),
        widgets::suggested(
            if running { "Stop" } else { "Run" },
            if running {
                Message::TerminalStop
            } else {
                Message::TerminalRun
            },
            t
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    container(column![header, output, input].spacing(5))
        .width(Length::Fill)
        .padding(Padding::from([6, 12]))
        .style(theme::container_style(t, Some(t.panel), 0.0, Some(t.line)))
        .into()
}
