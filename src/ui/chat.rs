//! The chat log: turns, user bubbles, markdown, tool cards with approvals,
//! compaction notes and the docked composer.

use iced::widget::text::{Rich, Span};
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Font, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use super::{composer, home, todo, trajectory};
use crate::model::conversation::{self, ConversationTurn, TurnSegment};
use crate::model::markdown::{self, Block, Inline};
use crate::model::toolmeta;
use crate::model::types::{AssistantMessage, ToolMessage, ToolRunStatus};
use crate::store::{App, ChatViewMode, Message};

// ---------------------------------------------------------------------------
// Inline markdown
// ---------------------------------------------------------------------------

fn inline_spans(items: &[Inline], size: f32, t: Tokens) -> Vec<Span<'static, String, Font>> {
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::default()
    };
    let italic = Font {
        style: iced::font::Style::Italic,
        ..Font::default()
    };
    items
        .iter()
        .map(|item| match item {
            Inline::Text(value) => Span::new(value.clone()).size(size).color(t.ink),
            Inline::Code(value) => Span::new(value.clone())
                .size(size - 0.5)
                .color(t.syn_string)
                .font(Font::MONOSPACE),
            Inline::Strong(value) => Span::new(value.clone()).size(size).color(t.ink).font(bold),
            Inline::Emphasis(value) => Span::new(value.clone())
                .size(size)
                .color(t.ink)
                .font(italic),
            Inline::Strike(value) => Span::new(value.clone())
                .size(size)
                .color(t.muted)
                .strikethrough(true),
            Inline::Link { text, url } => Span::new(text.clone())
                .size(size)
                .color(t.link)
                .underline(true)
                .link(url.clone()),
        })
        .collect()
}

fn inline_element(items: &[Inline], size: f32, t: Tokens) -> Element<'static, Message> {
    Rich::with_spans(inline_spans(items, size, t))
        .size(size)
        .on_link_click(|url: String| Message::OpenLink(url))
        .into()
}

fn code_block(lang: &str, code: &str, t: Tokens) -> Element<'static, Message> {
    let label = if lang.trim().is_empty() {
        "code".to_string()
    } else {
        lang.trim().to_string()
    };
    let head = row![
        text(label).size(10.5).color(t.faint),
        Space::new().width(Length::Fill),
        button(icons::icon(icons::COPY, 12.0).color(t.faint))
            .on_press(Message::Copy(code.to_string()))
            .padding(Padding::from([3, 4]))
            .style(theme::icon_button_style(t)),
    ]
    .align_y(Alignment::Center);
    container(
        column![
            head,
            text(code.to_string())
                .size(12)
                .color(t.ink)
                .font(Font::MONOSPACE),
        ]
        .spacing(4),
    )
    .width(Length::Fill)
    .padding(Padding::from([9, 11]))
    .style(theme::container_style(
        t,
        Some(t.raised),
        10.0,
        Some(theme::alpha(t.line, 0.8)),
    ))
    .into()
}

fn markdown_view(source: &str, size: f32, t: Tokens) -> Element<'static, Message> {
    let blocks = markdown::parse(source);
    let mut body = column![].spacing(8).width(Length::Fill);
    for block in blocks {
        body = body.push(match block {
            Block::Paragraph(items) => inline_element(&items, size, t),
            Block::Heading(level, items) => inline_element(
                &items,
                match level {
                    1 => size + 7.0,
                    2 => size + 4.0,
                    3 => size + 2.0,
                    _ => size + 0.5,
                },
                t,
            ),
            Block::Code { lang, code } => code_block(&lang, &code, t),
            Block::List { ordered, items } => {
                let mut lines = column![].spacing(4);
                for (index, item) in items.iter().enumerate() {
                    let bullet = if ordered {
                        format!("{}.", index + 1)
                    } else {
                        "•".to_string()
                    };
                    lines = lines.push(
                        row![
                            text(bullet).size(size).color(t.muted),
                            inline_element(&item, size, t),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Start),
                    );
                }
                lines.into()
            }
            Block::Quote(items) => container(inline_element(&items, size, t))
                .width(Length::Fill)
                .padding(Padding::from([7, 10]))
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(t.ink, 0.045)),
                    8.0,
                    None,
                ))
                .into(),
            Block::Rule => widgets::divider(t),
            Block::Table { headers, rows } => {
                let mut lines = column![].spacing(3);
                if !headers.is_empty() {
                    let mut head: Vec<Element<'static, Message>> = Vec::new();
                    for cell in headers {
                        head.push(widgets::strong(cell.clone(), size - 1.0, t.ink));
                    }
                    lines = lines.push(row(head).spacing(12));
                }
                for cells in rows {
                    let mut line: Vec<Element<'static, Message>> = Vec::new();
                    for cell in cells {
                        line.push(text(cell).size(size - 1.0).color(t.muted).into());
                    }
                    lines = lines.push(row(line).spacing(12));
                }
                container(lines)
                    .width(Length::Fill)
                    .padding(Padding::from([9, 11]))
                    .style(theme::container_style(t, Some(t.raised), 10.0, None))
                    .into()
            }
        });
    }
    body.into()
}

// ---------------------------------------------------------------------------
// Turns
// ---------------------------------------------------------------------------

fn user_bubble<'a>(
    content: &str,
    attachments: &[String],
    t: Tokens,
    size: f32,
) -> Element<'a, Message> {
    let mut body = column![text(content.to_string())
        .size(size)
        .color(t.ink)
        .width(Length::Fill),]
    .spacing(5)
    .width(Length::Fill);
    if !attachments.is_empty() {
        body = body.push(text(attachments.join(" · ")).size(11).color(t.faint));
    }
    container(
        container(body)
            .width(Length::Shrink)
            .max_width(620.0)
            .padding(Padding::from([9, 13]))
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.accent, if t.dark { 0.20 } else { 0.12 })),
                18.0,
                None,
            )),
    )
    .width(Length::Fill)
    .align_x(Alignment::End)
    .into()
}

fn status_color(status: ToolRunStatus, t: Tokens) -> iced::Color {
    match status {
        ToolRunStatus::Running => t.accent,
        ToolRunStatus::Awaiting => t.warning,
        ToolRunStatus::Done => t.success,
        ToolRunStatus::Error | ToolRunStatus::Denied => t.danger,
    }
}

fn tool_summary(tool: &ToolMessage) -> String {
    let call = &tool.call;
    let value = match call.name.as_str() {
        "shell" => call.arg_str("command"),
        "grep" => call.arg_str("pattern"),
        "web_search" => call.arg_str("query"),
        "read_url" => call.arg_str("url"),
        "git" => call.arg_str("action"),
        "subagent" => call.arg_str("task"),
        "skill" => call.arg_str("name"),
        "ask_question" => call.arg_str("question"),
        "todo_write" => None,
        _ => call.arg_str("path"),
    };
    let mut text = value.unwrap_or("").replace('\n', " ");
    if text.chars().count() > 90 {
        text = text.chars().take(89).collect::<String>() + "…";
    }
    text
}

fn tool_body<'a>(tool: &ToolMessage, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(7).width(Length::Fill);
    if tool.status == ToolRunStatus::Awaiting {
        body = body.push(
            column![
                text(toolmeta::approval_copy(&tool.call.name))
                    .size(12)
                    .color(t.muted),
                row![
                    widgets::suggested(
                        "Allow",
                        Message::ApproveTool {
                            call_id: tool.call.id.clone(),
                            allow: true,
                        },
                        t
                    ),
                    widgets::outlined(
                        "Deny",
                        Message::ApproveTool {
                            call_id: tool.call.id.clone(),
                            allow: false,
                        },
                        t
                    ),
                ]
                .spacing(7),
            ]
            .spacing(7),
        );
    }
    if let Some(result) = &tool.result {
        let cleaned = crate::model::ansi::strip(result);
        let mut truncated = cleaned.clone();
        if truncated.chars().count() > 4000 {
            truncated = truncated.chars().take(4000).collect::<String>() + "\n…";
        }
        if !truncated.trim().is_empty() {
            body = body.push(
                container(
                    text(truncated)
                        .size(11.5)
                        .color(t.ink)
                        .font(Font::MONOSPACE),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 10]))
                .style(theme::container_style(t, Some(t.raised), 9.0, None)),
            );
        }
    }
    if let Some(diff) = &tool.diff {
        body = body.push(
            row![
                text(format!("+{}", diff.added)).size(11).color(t.success),
                text(format!("−{}", diff.removed)).size(11).color(t.danger),
            ]
            .spacing(8),
        );
    }
    if let Some(error) = tool
        .data
        .as_ref()
        .and_then(|data| data.get("error"))
        .and_then(|value| value.as_str())
    {
        body = body.push(text(error.to_string()).size(11.5).color(t.danger));
    }
    body.into()
}

fn tool_card<'a>(app: &App, tool: &ToolMessage, t: Tokens) -> Element<'a, Message> {
    let expanded = !tool.status.is_settled() || app.expanded.contains(&tool.id);
    let color = status_color(tool.status, t);
    let summary = tool_summary(tool);
    let chevron = if expanded {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    let mut header = row![
        container(
            text(toolmeta::glyph(&tool.call.name).to_string())
                .size(12)
                .color(color)
        )
        .padding(5)
        .style(theme::container_style(
            t,
            Some(theme::alpha(color, 0.12)),
            8.0,
            None
        )),
        text(toolmeta::label(&tool.call.name))
            .size(12.5)
            .color(t.ink)
            .font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::default()
            }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    if !summary.is_empty() {
        header = header.push(
            text(summary)
                .size(11.5)
                .color(t.muted)
                .font(Font::MONOSPACE),
        );
    }
    header = header.push(Space::new().width(Length::Fill));
    let duration = toolmeta::duration_label(tool.duration_ms);
    if !duration.is_empty() {
        header = header.push(text(duration).size(10.5).color(t.faint));
    }
    header = header.push(
        text(toolmeta::status_label(tool.status).to_string())
            .size(10.5)
            .color(color),
    );
    header = header.push(
        button(icons::icon(chevron, 12.0).color(t.faint))
            .on_press(Message::ToggleExpand(tool.id.clone()))
            .padding(Padding::from([3, 4]))
            .style(theme::icon_button_style(t)),
    );

    let card = column![
        header,
        if expanded {
            tool_body(tool, t)
        } else {
            widgets::empty()
        },
    ]
    .spacing(if expanded { 7 } else { 0 });

    container(card)
        .width(Length::Fill)
        .padding(Padding::from([7, 9]))
        .style(theme::container_style(
            t,
            Some(t.card),
            11.0,
            Some(theme::alpha(
                if tool.status == ToolRunStatus::Awaiting {
                    t.warning
                } else {
                    t.line
                },
                0.7,
            )),
        ))
        .into()
}

fn tools_group<'a>(
    app: &App,
    tools: &[ToolMessage],
    turn_id: &str,
    t: Tokens,
) -> Element<'a, Message> {
    if tools.len() > 1
        && app.settings.auto_collapse_work
        && tools.iter().all(|tool| tool.status.is_settled())
        && !app.expanded.contains(turn_id)
    {
        let failed = tools
            .iter()
            .filter(|tool| matches!(tool.status, ToolRunStatus::Error | ToolRunStatus::Denied))
            .count();
        let color = if failed > 0 { t.danger } else { t.success };
        return button(
            row![
                icons::icon(icons::WRENCH, 13.0).color(color),
                text(format!(
                    "Used {} tools{}",
                    tools.len(),
                    if failed > 0 {
                        format!(" · {failed} failed")
                    } else {
                        String::new()
                    }
                ))
                .size(12)
                .color(t.muted),
                Space::new().width(Length::Fill),
                icons::icon(icons::CHEVRON_RIGHT, 13.0).color(t.faint),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleExpand(turn_id.to_string()))
        .padding(Padding::from([7, 9]))
        .width(Length::Fill)
        .style(theme::button_style(t, None, t.muted, 10.0, None))
        .into();
    }
    let mut body = column![].spacing(5).width(Length::Fill);
    if tools.len() > 1 {
        body = body.push(
            button(
                row![
                    icons::icon(icons::CHEVRON_DOWN, 12.0).color(t.faint),
                    text(format!("Used {} tools", tools.len()))
                        .size(11.5)
                        .color(t.muted),
                ]
                .spacing(5),
            )
            .on_press(Message::ToggleExpand(turn_id.to_string()))
            .padding(Padding::from([1, 4]))
            .style(theme::quiet_button(t)),
        );
    }
    for tool in tools {
        body = body.push(tool_card(app, tool, t));
    }
    body.into()
}

fn assistant_block<'a>(message: &AssistantMessage, t: Tokens, size: f32) -> Element<'a, Message> {
    if let Some(meta) = &message.compaction {
        let trigger = match meta.trigger.as_str() {
            "manual" => "Compacted manually",
            "auto" => "Compacted automatically",
            _ => "Compacted",
        };
        let mut note = row![
            widgets::divider(t),
            text(format!(
                "{} · {} turns · {} tool calls",
                trigger, meta.turns, meta.tool_calls
            ))
            .size(10.5)
            .color(t.faint),
            widgets::divider(t),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if !meta.files.is_empty() {
            note = note.push(text(meta.files.join(", ")).size(10.5).color(t.faint));
        }
        return container(note)
            .width(Length::Fill)
            .padding(Padding::from([4, 0]))
            .into();
    }

    let mut body = column![].spacing(7).width(Length::Fill);
    if !message.reasoning.trim().is_empty() {
        body = body.push(
            container(
                column![
                    text("Reasoning").size(10.5).color(t.faint),
                    text(message.reasoning.clone()).size(12).color(t.muted),
                ]
                .spacing(3),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 9]))
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.ink, 0.04)),
                9.0,
                None,
            )),
        );
    }
    if !message.content.trim().is_empty() {
        body = body.push(markdown_view(&message.content, size, t));
    }
    if let Some(error) = &message.error {
        if !error.trim().is_empty() {
            body = body.push(
                container(
                    row![
                        icons::icon(icons::CIRCLE_ALERT, 13.0).color(t.danger),
                        text(error.clone()).size(12).color(t.danger),
                    ]
                    .spacing(6),
                )
                .padding(Padding::from([6, 9]))
                .width(Length::Fill)
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(t.danger, 0.10)),
                    9.0,
                    None,
                )),
            );
        }
    }
    if message.stopped {
        body = body.push(text("Stopped").size(11).color(t.warning));
    }
    let meta = conversation::assistant_meta_line(message, true);
    if !meta.is_empty() {
        body = body.push(
            row![
                text(meta).size(10.5).color(t.faint),
                Space::new().width(Length::Fill),
                button(
                    row![
                        icons::icon(icons::COPY, 11.0).color(t.faint),
                        text("Copy").size(10.5).color(t.faint),
                    ]
                    .spacing(4),
                )
                .on_press(Message::Copy(message.content.clone()))
                .padding(Padding::from([2, 4]))
                .style(theme::quiet_button(t)),
            ]
            .align_y(Alignment::Center),
        );
    }
    body.into()
}

fn turn_block<'a>(
    app: &App,
    turn: &ConversationTurn,
    t: Tokens,
    size: f32,
) -> Element<'a, Message> {
    let mut body = column![].spacing(9).width(Length::Fill);
    if let Some(user) = &turn.user {
        let attachments: Vec<String> = user
            .attachments
            .as_ref()
            .map(|items| items.iter().map(|item| item.name.clone()).collect())
            .unwrap_or_default();
        body = body.push(user_bubble(&user.content, &attachments, t, size + 0.5));
    }
    let mut had_tools = false;
    for segment in &turn.segments {
        match segment {
            TurnSegment::Tools(tools) => {
                had_tools = true;
                body = body.push(tools_group(app, tools, &turn.id, t));
            }
            TurnSegment::Assistant(message) => {
                body = body.push(assistant_block(message, t, size));
            }
        }
    }
    if had_tools
        && app.running_session().is_none()
        && turn.tools().iter().all(|tool| tool.status.is_settled())
    {
        body = body.push(
            row![
                icons::icon(icons::CIRCLE_CHECK, 12.0).color(t.success),
                text("Task completed").size(11).color(t.muted),
            ]
            .spacing(5),
        );
    }
    body.into()
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

fn conversation<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let Some(session) = app.active() else {
        return home::view(app);
    };
    let size = app.settings.chat_font_size;
    let turns = conversation::group_conversation_turns(&session.messages);
    let mut log = column![].spacing(16).width(Length::Fill);
    for turn in &turns {
        log = log.push(turn_block(app, turn, t, size));
    }
    if !app.todos.is_empty() {
        log = log.push(todo::card(app));
    }
    let inner = container(log).width(Length::Fill).max_width(886.0);
    let mut scroller = scrollable(
        container(inner)
            .width(Length::Fill)
            .padding(Padding::from([16, 18]))
            .center_x(Length::Fill),
    )
    .style(theme::scroll_style(t))
    .height(Length::Fill);
    if app.scroll_to_bottom {
        scroller = scroller.anchor_bottom();
    }
    scroller.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    if app.view == ChatViewMode::Trajectory {
        return trajectory::view(app);
    }
    let has_messages = app
        .active()
        .map(|session| !session.messages.is_empty())
        .unwrap_or(false);
    if !has_messages {
        return home::view(app);
    }
    let dock = container(
        container(composer::view(app, false))
            .width(Length::Fill)
            .max_width(886.0),
    )
    .width(Length::Fill)
    .padding(Padding::from([6, 18]))
    .center_x(Length::Fill);
    column![conversation(app, t), dock]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}
