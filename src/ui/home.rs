//! Welcome screen: greeting, first-run hint, composer, starter cards and the
//! usage dashboard (heatmap + model ranking).

use super::composer;
use super::icons;
use super::theme::{self, Tokens};
use super::widgets;
use crate::model::types::now_ms;
use crate::model::usage::{self, UsageRange};
use crate::store::{App, Message, SettingsTab, UsageTab};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Element, Length, Padding};

const STARTERS: [(&str, char, &str); 3] = [
    (
        "Build a game",
        icons::GAMEPAD_2,
        "Build a small browser game as one self-contained index.html (canvas, no build step). Make it playable with keyboard and touch, with a score and a restart button. Put the whole file in a single html code block so I can preview it.",
    ),
    (
        "Design a landing page",
        icons::LAYOUT_TEMPLATE,
        "Design a polished, responsive landing page for a small indie game studio. Choose a distinctive typographic style, keep it to one file, and put everything in a single html code block so I can preview it.",
    ),
    (
        "Trace a bug",
        icons::BUG,
        "Inspect this workspace for a real bug. Explain the root cause, make the smallest correct fix, and run the project checks.",
    ),
];

fn greeting_name(app: &App) -> String {
    let root = if app.workspace.name.trim().is_empty() {
        app.workspace.root.clone()
    } else {
        app.workspace.name.clone()
    };
    root.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .map(|part| part.to_string())
        .unwrap_or_else(|| "there".into())
}

fn connect_hint<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let connected = app.configured();
    let model_ready = !app.settings.model.trim().is_empty();
    if connected && model_ready {
        return widgets::empty();
    }
    let title = if connected {
        "Choose a model to start"
    } else {
        "Connect a provider to start"
    };
    let provider = crate::model::providers::provider_name(&app.settings.provider);
    let subtitle = if connected {
        "Open Settings → Models".to_string()
    } else {
        format!("Add an API key for {provider} in Settings → Models")
    };
    button(
        row![
            container(icons::icon(icons::KEY_ROUND, 16.0).color(t.link))
                .padding(7)
                .style(theme::container_style(
                    t,
                    Some(theme::alpha(t.link, 0.12)),
                    10.0,
                    None
                )),
            column![
                widgets::strong(title, 13.0, t.ink),
                text(subtitle).size(12).color(t.muted),
            ]
            .spacing(1),
            Space::new().width(Length::Fill),
            icons::icon(icons::CHEVRON_RIGHT, 15.0).color(t.faint),
        ]
        .align_y(Alignment::Center)
        .spacing(10),
    )
    .on_press(Message::OpenSettings(SettingsTab::Models))
    .padding(Padding::from([10, 12]))
    .width(Length::Fill)
    .style(theme::button_style(
        t,
        Some(t.card),
        t.ink,
        12.0,
        Some(theme::alpha(t.line, 0.7)),
    ))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let t = theme::tokens(app);
    let name = greeting_name(app);
    let mut greeting = column![].spacing(8).align_x(Alignment::Center);
    if app.settings.show_mascot {
        greeting = greeting.push(
            container(icons::icon(icons::SPARKLES, 26.0).color(t.accent))
                .padding(16)
                .style(theme::container_style(t, Some(t.accent_soft), 20.0, None)),
        );
    }
    greeting = greeting
        .push(
            text("What should we build, ")
                .size(26)
                .color(t.ink)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..iced::Font::default()
                }),
        )
        .push(
            text(name.clone())
                .size(26)
                .color(t.accent)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..iced::Font::default()
                }),
        )
        .push(
            text("Local-first agent. Your folder, your keys, your machine.")
                .size(13)
                .color(t.muted),
        );

    // The title is split into two widgets so the name can be accent-coloured.
    let title_row = row![
        text("What should we build, ")
            .size(26)
            .color(t.ink)
            .font(iced::Font {
                weight: iced::font::Weight::Bold,
                ..iced::Font::default()
            }),
        text(format!("{name}?"))
            .size(26)
            .color(t.accent)
            .font(iced::Font {
                weight: iced::font::Weight::Bold,
                ..iced::Font::default()
            }),
    ]
    .align_y(Alignment::Center);

    let mut welcome = column![].spacing(22);
    if app.settings.show_mascot {
        welcome = welcome.push(greeting);
    } else {
        welcome = welcome.push(
            column![
                title_row,
                text("Local-first agent. Your folder, your keys, your machine.")
                    .size(13)
                    .color(t.muted),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        );
    }

    welcome = welcome.push(connect_hint(app, t));
    welcome = welcome.push(composer::view(app, true));
    welcome = welcome.push(starter_group(t));
    welcome = welcome.push(dashboard(app, t));

    let body = container(container(welcome).width(Length::Fill).max_width(760.0))
        .width(Length::Fill)
        .padding(Padding::from([24, 18]))
        .center_x(Length::Fill);

    iced::widget::scrollable(body)
        .style(theme::scroll_style(t))
        .height(Length::Fill)
        .into()
}

fn starter_group<'a>(t: Tokens) -> Element<'a, Message> {
    let mut cards: Vec<Element<'a, Message>> = Vec::new();
    for (index, (label, glyph, prompt)) in STARTERS.iter().enumerate() {
        let tint = match index % 3 {
            0 => theme::alpha(t.link, 0.15),
            1 => theme::alpha(t.syn_keyword, 0.14),
            _ => theme::alpha(t.success, 0.14),
        };
        let fg = match index % 3 {
            0 => t.link,
            1 => t.syn_keyword,
            _ => t.success,
        };
        cards.push(
            button(
                row![
                    container(icons::icon(*glyph, 15.0).color(fg))
                        .padding(9)
                        .style(theme::container_style(t, Some(tint), 12.0, None)),
                    text(label.to_string())
                        .size(13)
                        .color(t.ink)
                        .font(iced::Font {
                            weight: iced::font::Weight::Semibold,
                            ..iced::Font::default()
                        }),
                    Space::new().width(Length::Fill),
                    icons::icon(icons::CHEVRON_RIGHT, 14.0).color(t.faint),
                ]
                .align_y(Alignment::Center)
                .spacing(10),
            )
            .on_press(Message::SetComposer((*prompt).to_string()))
            .padding(Padding::from([11, 12]))
            .width(Length::Fill)
            .style(theme::button_style(
                t,
                Some(t.card),
                t.ink,
                14.0,
                Some(theme::alpha(t.line, 0.65)),
            ))
            .into(),
        );
    }
    column![
        widgets::section_label("Get started", t),
        row(cards).spacing(8)
    ]
    .spacing(8)
    .into()
}

fn dashboard<'a>(app: &App, t: Tokens) -> Element<'a, Message> {
    let stats = usage::compute_usage(&app.chats, app.usage_range, now_ms());
    let tab_options = vec![
        (
            "Overview".to_string(),
            app.usage_tab == UsageTab::Overview,
            Message::SetUsageTab(UsageTab::Overview),
        ),
        (
            "Models".to_string(),
            app.usage_tab == UsageTab::Models,
            Message::SetUsageTab(UsageTab::Models),
        ),
    ];
    let range_options = vec![
        (
            "All".to_string(),
            app.usage_range == UsageRange::All,
            Message::SetUsageRange(UsageRange::All),
        ),
        (
            "30d".to_string(),
            app.usage_range == UsageRange::Days30,
            Message::SetUsageRange(UsageRange::Days30),
        ),
        (
            "7d".to_string(),
            app.usage_range == UsageRange::Days7,
            Message::SetUsageRange(UsageRange::Days7),
        ),
    ];

    let header = row![
        widgets::bold("Usage", 15.0, t.ink),
        Space::new().width(Length::Fill),
        widgets::segmented(tab_options, t),
        widgets::segmented(range_options, t),
    ]
    .align_y(Alignment::Center)
    .spacing(8);

    let body: Element<'a, Message> = match app.usage_tab {
        UsageTab::Overview => overview(app, &stats, t),
        UsageTab::Models => models(&stats, t),
    };

    column![header, body].spacing(8).into()
}

fn overview<'a>(_app: &App, stats: &usage::UsageStats, t: Tokens) -> Element<'a, Message> {
    let top_model = if stats.favorite_model == "—" {
        "—".to_string()
    } else {
        usage::short_model_name(&stats.favorite_model)
    };
    let rows = column![
        widgets::stat_row("Sessions", stats.sessions.to_string(), t),
        widgets::separator_row(t),
        widgets::stat_row("Messages", stats.messages.to_string(), t),
        widgets::separator_row(t),
        widgets::stat_row(
            "Total tokens",
            if stats.tokens > 0 {
                usage::format_tokens(stats.tokens)
            } else {
                "0".into()
            },
            t,
        ),
        widgets::separator_row(t),
        widgets::stat_row(
            "Credits spent",
            if stats.cost > 0.0 {
                usage::format_credits(stats.cost)
            } else {
                "—".into()
            },
            t,
        ),
        widgets::separator_row(t),
        widgets::stat_row("Active days", stats.active_days.to_string(), t),
        widgets::separator_row(t),
        widgets::stat_row("Peak hour", stats.peak_hour.clone(), t),
        widgets::separator_row(t),
        widgets::stat_row("Favorite model", top_model.clone(), t),
    ];

    let mut cells: Vec<Element<'a, Message>> = Vec::new();
    let weeks: Vec<&[usage::HeatmapDay]> = stats.heatmap.chunks(7).collect();
    for week in weeks {
        let mut days: Vec<Element<'a, Message>> = Vec::new();
        for day in week {
            let level = heat_level(day.count, stats.busiest_day);
            let background = match level {
                0 => theme::alpha(t.ink, 0.08),
                1 => theme::alpha(t.accent, 0.25),
                2 => theme::alpha(t.accent, 0.45),
                3 => theme::alpha(t.accent, 0.65),
                _ => theme::alpha(t.accent, 0.9),
            };
            days.push(
                iced::widget::tooltip(
                    container(Space::new().width(11).height(11)).style(theme::container_style(
                        t,
                        Some(background),
                        3.0,
                        None,
                    )),
                    text(format!(
                        "{} · {} message{}",
                        day.key,
                        day.count,
                        if day.count == 1 { "" } else { "s" }
                    ))
                    .size(11),
                    iced::widget::tooltip::Position::Top,
                )
                .into(),
            );
        }
        cells.push(column(days).spacing(3).into());
    }
    let heatmap = row(cells).spacing(3);

    let footer = if stats.messages == 0 {
        "No activity in this range yet. Send a message to start the graph.".to_string()
    } else {
        let mut line = format!(
            "You've used ~{} tokens across {} messages.",
            usage::format_tokens(stats.tokens),
            stats.messages
        );
        if stats.favorite_model != "—" {
            line.push_str(&format!(
                " · {}% on {}",
                stats.favorite_share,
                usage::short_model_name(&stats.favorite_model)
            ));
        }
        line
    };

    column![
        widgets::list_box(
            vec![
                rows.into(),
                container(heatmap).padding(Padding::from([10, 14])).into()
            ],
            t
        ),
        text(footer).size(12).color(t.muted),
    ]
    .spacing(8)
    .into()
}

fn models<'a>(stats: &usage::UsageStats, t: Tokens) -> Element<'a, Message> {
    if stats.models.is_empty() {
        return widgets::list_box(
            vec![container(
                column![
                    icons::icon(icons::CPU, 20.0).color(t.muted),
                    widgets::strong("No model usage yet", 13.0, t.ink),
                    text("Models appear here after you send a message.")
                        .size(12)
                        .color(t.muted),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .padding(Padding::from([26, 14]))
            .center_x(Length::Fill)
            .into()],
            t,
        );
    }
    let top = stats.models.first().map(|model| model.tokens).unwrap_or(0);
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (index, model) in stats.models.iter().take(6).enumerate() {
        if index > 0 {
            rows.push(widgets::separator_row(t));
        }
        let share = if top > 0 {
            (model.tokens as f32 / top as f32).max(0.04)
        } else {
            0.04
        };
        let mut cost = String::new();
        if model.cost > 0.0 {
            cost = format!(" · {}", usage::format_credits(model.cost));
        }
        rows.push(
            container(
                column![
                    row![
                        text(usage::short_model_name(&model.model))
                            .size(13)
                            .color(t.ink),
                        Space::new().width(Length::Fill),
                        text(format!(
                            "{} · {} msg{}",
                            usage::format_tokens(model.tokens),
                            model.messages,
                            cost
                        ))
                        .size(12)
                        .color(t.muted),
                    ]
                    .align_y(Alignment::Center),
                    widgets::bar(share, t),
                ]
                .spacing(5),
            )
            .padding(Padding::from([8, 14]))
            .width(Length::Fill)
            .into(),
        );
    }
    widgets::list_box(rows, t)
}

fn heat_level(count: u64, busiest: u64) -> u8 {
    if count == 0 {
        return 0;
    }
    if busiest <= 1 {
        return 2;
    }
    let scaled = 1.0 + (count as f64 / busiest as f64) * 3.0;
    scaled.min(4.0) as u8
}
