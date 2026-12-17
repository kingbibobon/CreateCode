//! The Adwaita-flavoured palette and the widget styles built from it.
//!
//! Every colour in the app comes from here.  The light and dark values are the
//! same RGB triplets as `src/index.css`, so the Rust remake keeps the original
//! surface hierarchy: flat fills, no gradients, no shadows, generous radii.

use crate::store::App;
use iced::widget::{
    button, checkbox, container, pick_list, progress_bar, rule, scrollable, text_editor,
    text_input, toggler,
};
use iced::{Background, Border, Color, Shadow, Theme};

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub canvas: Color,
    pub panel: Color,
    pub raised: Color,
    pub line: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub headerbar: Color,
    pub sidebar: Color,
    pub sidebar2: Color,
    pub card: Color,
    pub popover: Color,
    pub dialog: Color,
    pub link: Color,
    pub syn_keyword: Color,
    pub syn_string: Color,
    pub syn_number: Color,
    pub syn_title: Color,
    pub syn_attr: Color,
    pub dark: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub fn light() -> Tokens {
    Tokens {
        canvas: rgb(246, 246, 248),
        panel: rgb(246, 246, 248),
        raised: rgb(238, 238, 242),
        line: rgb(229, 229, 235),
        ink: rgb(48, 48, 56),
        muted: rgb(100, 100, 113),
        faint: rgb(140, 140, 153),
        accent: rgb(52, 120, 214),
        accent_soft: rgb(221, 234, 252),
        on_accent: rgb(255, 255, 255),
        success: rgb(30, 134, 90),
        warning: rgb(148, 98, 8),
        danger: rgb(190, 40, 52),
        headerbar: rgb(246, 246, 248),
        sidebar: rgb(236, 236, 241),
        sidebar2: rgb(240, 240, 244),
        card: rgb(255, 255, 255),
        popover: rgb(255, 255, 255),
        dialog: rgb(246, 246, 248),
        link: rgb(32, 98, 188),
        syn_keyword: rgb(129, 61, 156),
        syn_string: rgb(30, 128, 86),
        syn_number: rgb(178, 72, 8),
        syn_title: rgb(38, 100, 184),
        syn_attr: rgb(24, 112, 128),
        dark: false,
    }
}

pub fn dark() -> Tokens {
    Tokens {
        canvas: rgb(34, 34, 38),
        panel: rgb(34, 34, 38),
        raised: rgb(52, 52, 58),
        line: rgb(60, 60, 67),
        ink: rgb(238, 238, 242),
        muted: rgb(182, 182, 193),
        faint: rgb(138, 138, 150),
        accent: rgb(62, 134, 224),
        accent_soft: rgb(42, 62, 94),
        on_accent: rgb(255, 255, 255),
        success: rgb(130, 220, 170),
        warning: rgb(240, 212, 120),
        danger: rgb(255, 150, 146),
        headerbar: rgb(34, 34, 38),
        sidebar: rgb(43, 43, 48),
        sidebar2: rgb(39, 39, 44),
        card: rgb(49, 49, 55),
        popover: rgb(56, 56, 63),
        dialog: rgb(40, 40, 45),
        link: rgb(140, 190, 250),
        syn_keyword: rgb(205, 165, 232),
        syn_string: rgb(150, 226, 172),
        syn_number: rgb(250, 188, 125),
        syn_title: rgb(140, 190, 250),
        syn_attr: rgb(132, 210, 220),
        dark: true,
    }
}

pub fn is_dark(app: &App) -> bool {
    match app.settings.theme.as_str() {
        "dark" => true,
        "system" => app.system_dark,
        _ => false,
    }
}

pub fn tokens(app: &App) -> Tokens {
    if is_dark(app) {
        dark()
    } else {
        light()
    }
}

pub fn theme(app: &App) -> Theme {
    let t = tokens(app);
    Theme::custom(
        if t.dark {
            "CreateCode Dark"
        } else {
            "CreateCode Light"
        },
        iced::theme::Palette {
            background: t.canvas,
            text: t.ink,
            primary: t.accent,
            success: t.success,
            warning: t.warning,
            danger: t.danger,
        },
    )
}

pub fn alpha(color: Color, value: f32) -> Color {
    Color { a: value, ..color }
}

pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * amount,
        g: a.g + (b.g - a.g) * amount,
        b: a.b + (b.b - a.b) * amount,
        a: a.a + (b.a - a.a) * amount,
    }
}

pub fn border(color: Color, width: f32, radius: f32) -> Border {
    Border {
        color,
        width,
        radius: radius.into(),
    }
}

pub fn container_style(
    t: Tokens,
    background: Option<Color>,
    radius: f32,
    border_color: Option<Color>,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.ink),
        background: background.map(Background::Color),
        border: Border {
            color: border_color.unwrap_or(Color::TRANSPARENT),
            width: if border_color.is_some() { 1.0 } else { 0.0 },
            radius: radius.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn plain_style(t: Tokens) -> impl Fn(&Theme) -> container::Style {
    container_style(t, None, 0.0, None)
}

pub fn card_style(t: Tokens) -> impl Fn(&Theme) -> container::Style {
    container_style(t, Some(t.card), 18.0, Some(alpha(t.line, 0.65)))
}

pub fn button_style(
    t: Tokens,
    background: Option<Color>,
    foreground: Color,
    radius: f32,
    border_color: Option<Color>,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let base = background;
        let (bg, fg) = match status {
            button::Status::Disabled => (
                base.map(|color| alpha(color, 0.55)),
                alpha(foreground, 0.55),
            ),
            button::Status::Hovered => {
                let hovered = base
                    .map(|color| mix(color, t.ink, if t.dark { 0.10 } else { 0.055 }))
                    .or(Some(alpha(t.ink, 0.08)));
                (hovered, foreground)
            }
            button::Status::Pressed => {
                let pressed = base
                    .map(|color| mix(color, t.ink, if t.dark { 0.18 } else { 0.11 }))
                    .or(Some(alpha(t.ink, 0.14)));
                (pressed, foreground)
            }
            button::Status::Active => (base, foreground),
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: fg,
            border: Border {
                color: border_color.unwrap_or(Color::TRANSPARENT),
                width: if border_color.is_some() { 1.0 } else { 0.0 },
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn suggested_button(t: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    button_style(t, Some(t.accent), t.on_accent, 10.0, None)
}

pub fn quiet_button(t: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    button_style(t, None, t.ink, 10.0, None)
}

pub fn icon_button_style(t: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    button_style(t, None, t.muted, 8.0, None)
}

pub fn outlined_button(t: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    button_style(t, Some(t.card), t.ink, 10.0, Some(t.line))
}

pub fn danger_button(t: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    button_style(t, Some(t.danger), t.on_accent, 10.0, None)
}

pub fn text_input_style(
    t: Tokens,
    background: Color,
    radius: f32,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(background),
            border: Border {
                color: if focused {
                    alpha(t.accent, 0.7)
                } else {
                    t.line
                },
                width: 1.0,
                radius: radius.into(),
            },
            icon: t.muted,
            placeholder: t.faint,
            value: t.ink,
            selection: alpha(t.accent, 0.28),
        }
    }
}

pub fn editor_style(
    t: Tokens,
    background: Color,
    radius: f32,
) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_theme, status| {
        let focused = matches!(status, text_editor::Status::Focused { .. });
        text_editor::Style {
            background: Background::Color(background),
            border: Border {
                color: if focused {
                    alpha(t.accent, 0.7)
                } else {
                    t.line
                },
                width: 1.0,
                radius: radius.into(),
            },
            placeholder: t.faint,
            value: t.ink,
            selection: alpha(t.accent, 0.28),
        }
    }
}

pub fn scroll_style(t: Tokens) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_theme, _status| scrollable::Style {
        container: container::Style::default(),
        vertical_rail: scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(alpha(t.ink, 0.24)),
                border: Border::default().rounded(999),
            },
        },
        horizontal_rail: scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(alpha(t.ink, 0.24)),
                border: Border::default().rounded(999),
            },
        },
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(t.card),
            border: Border::default().rounded(999),
            shadow: Shadow::default(),
            icon: t.muted,
        },
    }
}

pub fn pick_style(t: Tokens) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_theme, status| {
        let focused = matches!(
            status,
            pick_list::Status::Hovered | pick_list::Status::Opened { .. }
        );
        pick_list::Style {
            text_color: t.ink,
            placeholder_color: t.faint,
            handle_color: t.muted,
            background: Background::Color(t.card),
            border: Border {
                color: if focused {
                    alpha(t.accent, 0.7)
                } else {
                    t.line
                },
                width: 1.0,
                radius: 10.0.into(),
            },
        }
    }
}

pub fn menu_style(t: Tokens) -> impl Fn(&Theme) -> iced::widget::overlay::menu::Style {
    move |_theme| iced::widget::overlay::menu::Style {
        background: Background::Color(t.popover),
        border: border(t.line, 1.0, 12.0),
        text_color: t.ink,
        selected_text_color: t.ink,
        selected_background: Background::Color(alpha(t.accent, 0.16)),
        shadow: Shadow::default(),
    }
}

pub fn rule_style(t: Tokens) -> impl Fn(&Theme) -> rule::Style {
    move |_theme| rule::Style {
        color: t.line,
        radius: 1.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

pub fn progress_style(t: Tokens) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme| progress_bar::Style {
        background: Background::Color(alpha(t.ink, 0.10)),
        bar: Background::Color(t.accent),
        border: Border::default().rounded(999),
    }
}

pub fn toggler_style(t: Tokens) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_theme, status| {
        let active = !matches!(status, toggler::Status::Disabled { .. });
        let on = matches!(
            status,
            toggler::Status::Active { is_toggled: true }
                | toggler::Status::Hovered { is_toggled: true }
        );
        toggler::Style {
            background: Background::Color(if on { t.accent } else { alpha(t.ink, 0.18) }),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(if active { t.on_accent } else { t.muted }),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(if active { t.ink } else { t.faint }),
            border_radius: Some(999.0.into()),
            padding_ratio: 0.12,
        }
    }
}

pub fn checkbox_style(t: Tokens) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |_theme, status| {
        let checked = matches!(
            status,
            checkbox::Status::Active { is_checked: true }
                | checkbox::Status::Hovered { is_checked: true }
        );
        checkbox::Style {
            background: Background::Color(if checked { t.accent } else { t.card }),
            icon_color: t.on_accent,
            border: Border {
                color: if checked { t.accent } else { t.line },
                width: 1.0,
                radius: 5.0.into(),
            },
            text_color: Some(t.ink),
        }
    }
}

/// Blends the syntax colour used by a fenced code block for a token.
pub fn code_color(t: Tokens, kind: &str) -> Color {
    match kind {
        "keyword" => t.syn_keyword,
        "string" => t.syn_string,
        "number" => t.syn_number,
        "title" => t.syn_title,
        "attr" => t.syn_attr,
        _ => t.ink,
    }
}

pub fn ansi_color(t: Tokens, color: crate::model::ansi::AnsiColor) -> Color {
    use crate::model::ansi::AnsiColor;
    match color {
        AnsiColor::Black => rgb(40, 40, 44),
        AnsiColor::Red => rgb(200, 60, 60),
        AnsiColor::Green => t.success,
        AnsiColor::Yellow => t.warning,
        AnsiColor::Blue => t.link,
        AnsiColor::Magenta => t.syn_keyword,
        AnsiColor::Cyan => t.syn_attr,
        AnsiColor::White => t.ink,
        AnsiColor::BrightBlack => t.faint,
        AnsiColor::BrightRed => t.danger,
        AnsiColor::BrightGreen => t.success,
        AnsiColor::BrightYellow => t.warning,
        AnsiColor::BrightBlue => t.accent,
        AnsiColor::BrightMagenta => t.syn_keyword,
        AnsiColor::BrightCyan => t.syn_attr,
        AnsiColor::BrightWhite => t.ink,
        AnsiColor::Indexed(index) => indexed_color(index),
        AnsiColor::Rgb(r, g, b) => rgb(r, g, b),
    }
}

fn indexed_color(index: u8) -> Color {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (170, 0, 0),
        (0, 170, 0),
        (170, 85, 0),
        (0, 0, 170),
        (170, 0, 170),
        (0, 170, 170),
        (170, 170, 170),
        (85, 85, 85),
        (255, 85, 85),
        (85, 255, 85),
        (255, 255, 85),
        (85, 85, 255),
        (255, 85, 255),
        (85, 255, 255),
        (255, 255, 255),
    ];
    if index < 16 {
        let (r, g, b) = BASE[index as usize];
        return rgb(r, g, b);
    }
    if index < 232 {
        let value = index - 16;
        let steps = [0u8, 95, 135, 175, 215, 255];
        return rgb(
            steps[(value / 36) as usize],
            steps[((value % 36) / 6) as usize],
            steps[(value % 6) as usize],
        );
    }
    let level = 8 + (index - 232) * 10;
    rgb(level, level, level)
}
