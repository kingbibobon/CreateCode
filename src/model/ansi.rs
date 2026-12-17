//! ANSI SGR parsing for the built-in terminal.
//!
//! The daemon streams raw command output. This module turns it into lines of
//! styled spans and drops cursor movement/control bytes the terminal does not
//! render. It supports the 16 basic colours, bright colours, 256-colour and
//! true-colour SGR, plus bold, dim, italic, underline and inverse.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnsiColor {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnsiStyle {
    pub fg: Option<AnsiColor>,
    pub bg: Option<AnsiColor>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsiSpan {
    pub text: String,
    pub style: AnsiStyle,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnsiLine {
    pub spans: Vec<AnsiSpan>,
}

impl AnsiLine {
    pub fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }
}

pub fn strip(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(next) = chars.next() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

pub fn parse(input: &str) -> Vec<AnsiLine> {
    let mut lines: Vec<AnsiLine> = Vec::new();
    let mut current = AnsiLine::default();
    let mut style = AnsiStyle::default();
    let mut chars = input.chars().peekable();
    let mut pending = String::new();

    let flush = |pending: &mut String, current: &mut AnsiLine, style: &AnsiStyle| {
        if !pending.is_empty() {
            current.spans.push(AnsiSpan {
                text: std::mem::take(pending),
                style: style.clone(),
            });
        }
    };

    while let Some(ch) = chars.next() {
        match ch {
            '\u{1b}' => {
                flush(&mut pending, &mut current, &style);
                if chars.peek() == Some(&'[') {
                    chars.next();
                    let mut params = String::new();
                    let mut final_ch = None;
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            final_ch = Some(next);
                            break;
                        }
                        params.push(next);
                    }
                    if final_ch == Some('m') {
                        apply_sgr(&params, &mut style);
                    }
                }
            }
            '\n' => {
                flush(&mut pending, &mut current, &style);
                lines.push(std::mem::take(&mut current));
            }
            '\r' => {}
            '\t' => pending.push_str("    "),
            '\u{8}' => {
                pending.pop();
            }
            other => pending.push(other),
        }
    }
    flush(&mut pending, &mut current, &style);
    if !current.spans.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

fn apply_sgr(params: &str, style: &mut AnsiStyle) {
    let codes: Vec<u32> = params
        .split(';')
        .map(|part| part.trim().parse::<u32>().unwrap_or(0))
        .collect();
    if codes.is_empty() {
        *style = AnsiStyle::default();
        return;
    }
    let mut index = 0;
    while index < codes.len() {
        match codes[index] {
            0 => *style = AnsiStyle::default(),
            1 => style.bold = true,
            2 => style.dim = true,
            3 => style.italic = true,
            4 => style.underline = true,
            7 => style.inverse = true,
            22 => {
                style.bold = false;
                style.dim = false;
            }
            23 => style.italic = false,
            24 => style.underline = false,
            27 => style.inverse = false,
            30..=37 => style.fg = Some(basic((codes[index] - 30) as u8, false)),
            39 => style.fg = None,
            40..=47 => style.bg = Some(basic((codes[index] - 40) as u8, false)),
            49 => style.bg = None,
            90..=97 => style.fg = Some(basic((codes[index] - 90) as u8, true)),
            100..=107 => style.bg = Some(basic((codes[index] - 100) as u8, true)),
            38 | 48 => {
                let target_fg = codes[index] == 38;
                if index + 1 < codes.len() && codes[index + 1] == 5 && index + 2 < codes.len() {
                    let color = AnsiColor::Indexed(codes[index + 2] as u8);
                    if target_fg {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                    index += 2;
                } else if index + 1 < codes.len()
                    && codes[index + 1] == 2
                    && index + 4 < codes.len()
                {
                    let color = AnsiColor::Rgb(
                        codes[index + 2] as u8,
                        codes[index + 3] as u8,
                        codes[index + 4] as u8,
                    );
                    if target_fg {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                    index += 4;
                }
            }
            _ => {}
        }
        index += 1;
    }
}

fn basic(index: u8, bright: bool) -> AnsiColor {
    match (index, bright) {
        (0, false) => AnsiColor::Black,
        (1, false) => AnsiColor::Red,
        (2, false) => AnsiColor::Green,
        (3, false) => AnsiColor::Yellow,
        (4, false) => AnsiColor::Blue,
        (5, false) => AnsiColor::Magenta,
        (6, false) => AnsiColor::Cyan,
        (7, false) => AnsiColor::White,
        (0, true) => AnsiColor::BrightBlack,
        (1, true) => AnsiColor::BrightRed,
        (2, true) => AnsiColor::BrightGreen,
        (3, true) => AnsiColor::BrightYellow,
        (4, true) => AnsiColor::BrightBlue,
        (5, true) => AnsiColor::BrightMagenta,
        (6, true) => AnsiColor::BrightCyan,
        _ => AnsiColor::BrightWhite,
    }
}

impl AnsiColor {
    /// Approximate RGB used by the terminal view.
    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            AnsiColor::Black => (0, 0, 0),
            AnsiColor::Red => (205, 49, 49),
            AnsiColor::Green => (13, 188, 121),
            AnsiColor::Yellow => (229, 229, 16),
            AnsiColor::Blue => (36, 114, 200),
            AnsiColor::Magenta => (188, 63, 188),
            AnsiColor::Cyan => (17, 168, 205),
            AnsiColor::White => (229, 229, 229),
            AnsiColor::BrightBlack => (102, 102, 102),
            AnsiColor::BrightRed => (241, 76, 76),
            AnsiColor::BrightGreen => (35, 209, 139),
            AnsiColor::BrightYellow => (245, 245, 67),
            AnsiColor::BrightBlue => (59, 142, 234),
            AnsiColor::BrightMagenta => (214, 112, 214),
            AnsiColor::BrightCyan => (41, 184, 219),
            AnsiColor::BrightWhite => (255, 255, 255),
            AnsiColor::Indexed(index) => indexed(index),
            AnsiColor::Rgb(red, green, blue) => (red, green, blue),
        }
    }
}

fn indexed(index: u8) -> (u8, u8, u8) {
    match index {
        0..=15 => basic(index % 8, index >= 8).rgb(),
        16..=231 => {
            let value = index - 16;
            let steps = [0u8, 95, 135, 175, 215, 255];
            (
                steps[(value / 36) as usize],
                steps[((value % 36) / 6) as usize],
                steps[(value % 6) as usize],
            )
        }
        _ => {
            let level = 8 + (index - 232) * 10;
            (level, level, level)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_escape_sequences() {
        assert_eq!(strip("\u{1b}[31mred\u{1b}[0m plain"), "red plain");
    }

    #[test]
    fn parses_colors_and_resets() {
        let lines = parse("\u{1b}[1;31mError\u{1b}[0m ok\nnext");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans[0].text, "Error");
        assert!(lines[0].spans[0].style.bold);
        assert_eq!(lines[0].spans[0].style.fg, Some(AnsiColor::Red));
        assert_eq!(lines[0].spans[1].text, " ok");
        assert_eq!(lines[0].spans[1].style, AnsiStyle::default());
        assert_eq!(lines[1].text(), "next");
    }

    #[test]
    fn parses_indexed_and_true_color() {
        let lines = parse("\u{1b}[38;5;196mx\u{1b}[0m \u{1b}[38;2;1;2;3my");
        assert_eq!(lines[0].spans[0].style.fg, Some(AnsiColor::Indexed(196)));
        assert_eq!(lines[0].spans[1].text, " ");
        assert_eq!(lines[0].spans[2].style.fg, Some(AnsiColor::Rgb(1, 2, 3)));
    }
}
