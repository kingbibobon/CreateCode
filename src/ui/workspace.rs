//! The workspace panel: open folder, file tree, Git actions and project notes.

use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::store::{App, Message};

fn folder_picker<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    column![
        row![
            widgets::text_field(
                &app.workspace_path,
                "/home/you/project",
                Message::WorkspacePathChanged,
                t
            ),
            widgets::suggested(
                "Open folder",
                Message::OpenWorkspace(app.workspace_path.clone()),
                t
            ),
            widgets::outlined("Refresh", Message::RefreshWorkspace, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text("Type an absolute path, or pick one of the recent folders below.")
            .size(11)
            .color(t.faint),
    ]
    .spacing(5)
    .into()
}

fn recent<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let mut list: Vec<Element<'a, Message>> = Vec::new();
    for (index, record) in app.workspace.workspaces.iter().enumerate() {
        let name = if record.name.trim().is_empty() {
            record.path.clone()
        } else {
            record.name.clone()
        };
        list.push(
            row![
                button(
                    row![
                        icons::icon(icons::FOLDER, 14.0).color(t.muted),
                        text(name).size(12.5).color(t.ink),
                        Space::new().width(Length::Fill),
                        text(record.path.clone()).size(10.5).color(t.faint),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .on_press(Message::OpenWorkspace(record.path.clone()))
                .padding(Padding::from([6, 8]))
                .width(Length::Fill)
                .style(theme::button_style(t, None, t.ink, 8.0, None)),
                widgets::icon_button(icons::CLOSE, 12.0, Message::RemoveWorkspace(index), t),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        );
    }
    if list.is_empty() {
        list.push(
            container(text("No recent folders yet.").size(11.5).color(t.faint))
                .padding(Padding::from([6, 8]))
                .into(),
        );
    }
    widgets::list_box(list, t)
}

fn tree<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let mut entries: Vec<Element<'a, Message>> = Vec::new();
    if app.tree.is_empty() {
        entries.push(
            container(
                text(if app.workspace.available {
                    "This folder is empty."
                } else {
                    "Open a folder to see its files."
                })
                .size(11.5)
                .color(t.faint),
            )
            .padding(Padding::from([8, 6]))
            .into(),
        );
    }
    for entry in app.tree.iter().take(600) {
        let depth = entry.path.matches(['/', '\\']).count();
        let is_dir = entry.kind == "directory";
        let glyph = if is_dir {
            icons::FOLDER
        } else {
            icons::FILE_TEXT
        };
        let expanded = is_dir && app.expanded.contains(&entry.path);
        let mut line = row![
            icons::icon(
                if is_dir {
                    if expanded {
                        icons::FOLDER_OPEN
                    } else {
                        icons::FOLDER
                    }
                } else {
                    glyph
                },
                12.0
            )
            .color(if is_dir { t.syn_title } else { t.faint }),
            text(entry.name.clone())
                .size(12)
                .color(if is_dir { t.ink } else { t.muted })
                .width(Length::Fill),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if is_dir {
            line = line.push(widgets::icon_button(
                icons::TERMINAL,
                11.0,
                Message::OpenTerminalAt(entry.path.clone()),
                t,
            ));
        } else {
            line = line.push(text(format_bytes(entry.size)).size(10).color(t.faint));
        }
        let message = if is_dir {
            Message::ToggleExpand(entry.path.clone())
        } else {
            Message::SelectWorkspaceEntry(entry.path.clone())
        };
        entries.push(
            button(line)
                .on_press(message)
                .padding(Padding::from([2, 5 + depth as u16 * 10]))
                .width(Length::Fill)
                .style(theme::button_style(t, None, t.ink, 6.0, None))
                .into(),
        );
    }
    let head = row![
        widgets::section_label("Files", t),
        Space::new().width(Length::Fill),
        widgets::icon_button(icons::FILE_PLUS, 12.0, Message::NewFilePrompt, t),
        widgets::icon_button(icons::FOLDER_PLUS, 12.0, Message::NewFolderPrompt, t),
        widgets::icon_button(icons::TRASH_2, 12.0, Message::DeleteFilePrompt, t),
    ]
    .align_y(Alignment::Center)
    .spacing(1);
    column![
        head,
        container(
            scrollable(column(entries).spacing(0).width(Length::Fill))
                .style(theme::scroll_style(t))
                .height(Length::Fill)
        )
        .height(Length::Fill)
        .padding(Padding::from([2, 0]))
    ]
    .spacing(4)
    .height(Length::Fill)
    .into()
}

fn format_bytes(value: u64) -> String {
    if value >= 1_048_576 {
        format!("{:.1} MB", value as f64 / 1_048_576.0)
    } else if value >= 1024 {
        format!("{:.1} kB", value as f64 / 1024.0)
    } else {
        format!("{value} B")
    }
}

fn git_panel<'a>(app: &'a App, t: Tokens) -> Element<'a, Message> {
    let mut body = column![].spacing(6).width(Length::Fixed(320.0));
    body = body.push(
        row![
            widgets::section_label("Git", t),
            text(app.git.branch.clone()).size(11).color(t.muted),
            Space::new().width(Length::Fill),
            widgets::icon_button(icons::REFRESH_CW, 12.0, Message::GitRefresh, t),
        ]
        .align_y(Alignment::Center),
    );
    if !app.git.available {
        body = body.push(
            text(if app.git.error.trim().is_empty() {
                "Not a Git repository."
            } else {
                app.git.error.as_str()
            })
            .size(11.5)
            .color(t.faint),
        );
    } else {
        let mut changes: Vec<Element<'a, Message>> = Vec::new();
        for entry in app.git.entries.iter().take(40) {
            changes.push(
                row![
                    text(entry.status.clone())
                        .size(10.5)
                        .color(t.warning)
                        .font(iced::Font::MONOSPACE)
                        .width(Length::Fixed(30.0)),
                    text(entry.path.clone())
                        .size(11)
                        .color(t.muted)
                        .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::Fill)
                .into(),
            );
        }
        if changes.is_empty() {
            changes.push(text("Working tree clean.").size(11.5).color(t.faint).into());
        }
        body = body.push(widgets::list_box(changes, t));
        body = body.push(
            row![
                widgets::text_field(
                    &app.git_message,
                    "Commit message",
                    Message::GitMessageChanged,
                    t
                ),
                widgets::outlined("Commit", Message::GitAction("commit"), t),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                widgets::quiet("Stage all", Message::GitAction("add"), t),
                widgets::quiet("Pull", Message::GitAction("pull"), t),
                widgets::quiet("Push", Message::GitAction("push"), t),
                Space::new().width(Length::Fill),
                widgets::quiet("Status", Message::GitAction("status"), t),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }

    body = body.push(widgets::section_label("New entry", t));
    body = body.push(
        row![
            widgets::outlined("New file", Message::NewFilePrompt, t),
            widgets::outlined("New folder", Message::NewFolderPrompt, t),
            widgets::outlined("Create", Message::CreateWorkspaceEntry, t),
        ]
        .spacing(5),
    );
    body = body.push(widgets::section_label("Project instructions", t));
    match &app.project_instructions {
        Some((file, content)) => {
            body = body.push(
                container(
                    column![
                        text(file.clone()).size(10.5).color(t.faint),
                        text(content.chars().take(1200).collect::<String>())
                            .size(11)
                            .color(t.muted),
                    ]
                    .spacing(3),
                )
                .width(Length::Fill)
                .padding(Padding::from([7, 9]))
                .style(theme::container_style(t, Some(t.raised), 8.0, None)),
            )
        }
        None => {
            body = body.push(
                text("Add AGENTS.md or CLAUDE.md to give the agent project context.")
                    .size(11)
                    .color(t.faint),
            )
        }
    }
    body.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let subtitle = if app.workspace.root.trim().is_empty() {
        "No folder open".to_string()
    } else {
        app.workspace.root.clone()
    };
    let body = column![
        folder_picker(app, t),
        widgets::divider(t),
        row![
            column![widgets::section_label("Recent folders", t), recent(app, t),].spacing(4),
            Space::new().width(Length::Fixed(12.0)),
            container(tree(app, t)).width(Length::Fill),
        ]
        .height(Length::Fill),
        widgets::divider(t),
        git_panel(app, t),
    ]
    .spacing(8)
    .height(Length::Fill);
    widgets::modal(
        t,
        940.0,
        640.0,
        "Workspace",
        subtitle,
        container(body)
            .height(Length::Fill)
            .width(Length::Fill)
            .into(),
    )
}
