//! The deploy panel: provider choice, credentials, detection, logs and URL.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Font, Length, Padding};

use super::icons;
use super::theme;
use super::widgets;
use crate::store::{App, Message};

const PROVIDERS: [(&str, &str, &str); 3] = [
    (
        "cloudflare",
        "Cloudflare Pages",
        "Global edge, generous free tier",
    ),
    (
        "netlify",
        "Netlify",
        "Creates the site once, then reuses it",
    ),
    ("vercel", "Vercel", "Production deploy through the CLI"),
];

fn provider_name(id: &str) -> &'static str {
    PROVIDERS
        .iter()
        .find(|(provider, _, _)| *provider == id)
        .map(|(_, name, _)| *name)
        .unwrap_or("Hosting")
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let state = &app.deploy;
    let mut body = column![].spacing(8).width(Length::Fill);

    body = body.push(widgets::section_label("Host", t));
    let cards = PROVIDERS
        .iter()
        .map(|(id, label, blurb)| {
            let active = state.provider == *id;
            let color = if active { t.accent } else { t.muted };
            iced::widget::button(
                column![
                    row![
                        icons::icon(icons::CLOUD, 14.0).color(color),
                        text((*label).to_string()).size(12.5).color(t.ink),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                    text((*blurb).to_string()).size(10.5).color(t.faint),
                ]
                .spacing(3)
                .width(Length::Fill),
            )
            .on_press(Message::DeployProvider((*id).to_string()))
            .padding(Padding::from([9, 11]))
            .width(Length::Fill)
            .style(theme::button_style(
                t,
                if active {
                    Some(theme::alpha(t.accent, if t.dark { 0.20 } else { 0.10 }))
                } else {
                    Some(t.card)
                },
                t.ink,
                12.0,
                Some(if active { t.accent } else { t.line }),
            ))
            .into()
        })
        .collect::<Vec<_>>();
    body = body.push(row(cards).spacing(7));

    body = body.push(widgets::section_label("Credentials", t));
    body = body.push(
        row![
            widgets::secret_field(
                &state.token,
                "Personal access token / API token",
                Message::DeployTokenChanged,
                t
            ),
            widgets::suggested("Save token", Message::SaveDeployCredentials, t),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    let tools = app
        .deploy_tools
        .get(&state.provider)
        .map(|tool| {
            format!(
                "{} · {}",
                tool.label,
                if tool.installed {
                    if tool.version.trim().is_empty() {
                        "installed".to_string()
                    } else {
                        tool.version.clone()
                    }
                } else {
                    format!("missing — npm i -g {}", tool.pkg)
                }
            )
        })
        .unwrap_or_else(|| "No CLI information for this host.".to_string());
    body = body.push(text(tools).size(11).color(t.faint));

    body = body.push(
        row![
            widgets::outlined("Inspect project", Message::DeployDetect, t),
            if state.running {
                widgets::danger("Stop deploy", Message::DeployStop, t)
            } else {
                widgets::suggested("Deploy", Message::DeployStart, t)
            },
            Space::new().width(Length::Fill),
            if let Some(detection) = &state.detection {
                text(format!(
                    "{} · {} · {}",
                    if detection.framework.trim().is_empty() {
                        "static"
                    } else {
                        detection.framework.as_str()
                    },
                    detection.package_manager,
                    detection.output_dir
                ))
                .size(10.5)
                .color(t.faint)
                .into()
            } else {
                widgets::empty()
            },
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    );

    if let Some(detection) = &state.detection {
        body = body.push(widgets::list_box(
            vec![
                widgets::stat_row("Project", detection.name.clone(), t),
                widgets::separator_row(t),
                widgets::stat_row("Build command", detection.build_command.clone(), t),
                widgets::separator_row(t),
                widgets::stat_row("Output directory", detection.output_dir.clone(), t),
                widgets::separator_row(t),
                widgets::stat_row(
                    "Built",
                    (if detection.built { "Yes" } else { "No" }).to_string(),
                    t,
                ),
            ],
            t,
        ));
    }

    if !state.url.trim().is_empty() {
        body = body.push(
            container(
                row![
                    icons::icon(icons::GLOBE, 13.0).color(t.success),
                    text(state.url.clone()).size(12).color(t.link),
                    Space::new().width(Length::Fill),
                    widgets::link("Open site", Message::OpenLink(state.url.clone()), t),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 11]))
            .style(theme::container_style(
                t,
                Some(theme::alpha(t.success, 0.10)),
                9.0,
                None,
            )),
        );
    }
    if !state.error.trim().is_empty() {
        body = body.push(text(state.error.clone()).size(11.5).color(t.danger));
    }

    body = body.push(
        row![
            widgets::section_label("Logs", t),
            Space::new().width(Length::Fill),
            if state.running {
                text("Deploying…").size(10.5).color(t.accent).into()
            } else {
                widgets::empty()
            },
        ]
        .align_y(Alignment::Center),
    );
    let mut log_lines = column![].spacing(0);
    if state.logs.is_empty() {
        log_lines = log_lines.push(
            text("Run Inspect project to detect the build, then Deploy.")
                .size(11)
                .color(t.faint),
        );
    }
    for (stream, line) in state.logs.iter().rev().take(160).rev() {
        let color = match stream.as_str() {
            "stderr" => t.danger,
            "status" => t.accent,
            _ => t.muted,
        };
        log_lines = log_lines.push(
            text(line.clone())
                .size(10.5)
                .color(color)
                .font(Font::MONOSPACE),
        );
    }
    body = body.push(
        container(
            scrollable(log_lines)
                .style(theme::scroll_style(t))
                .height(Length::Fixed(180.0))
                .anchor_bottom(),
        )
        .width(Length::Fill)
        .padding(Padding::from([7, 9]))
        .style(theme::container_style(t, Some(t.card), 9.0, None)),
    );

    widgets::modal(
        t,
        900.0,
        660.0,
        "Deploy",
        format!(
            "Publish this project with {}",
            provider_name(&state.provider)
        ),
        body.into(),
    )
}
