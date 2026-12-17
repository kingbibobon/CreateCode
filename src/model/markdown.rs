//! A small, dependency-free Markdown reader tuned for chat replies.
//!
//! It is deliberately conservative: headings, paragraphs, fenced code, lists,
//! quotes, rules and simple pipe tables. Inline spans cover code, bold, italic,
//! strike-through and links. The UI turns these blocks into Iced widgets; tests
//! pin the parser so rendering cannot silently regress.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(String),
    Emphasis(String),
    Strike(String),
    Link { text: String, url: String },
}

impl Inline {
    pub fn text(&self) -> &str {
        match self {
            Inline::Text(value)
            | Inline::Code(value)
            | Inline::Strong(value)
            | Inline::Emphasis(value)
            | Inline::Strike(value) => value,
            Inline::Link { text, .. } => text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading(u8, Vec<Inline>),
    Code {
        lang: String,
        code: String,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Inline>>,
    },
    Quote(Vec<Inline>),
    Rule,
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

pub fn parse(input: &str) -> Vec<Block> {
    let normalized = input.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut blocks = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            index += 1;
            continue;
        }

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = &trimmed[..3];
            let lang = trimmed[3..].trim().to_string();
            let mut code = String::new();
            index += 1;
            while index < lines.len() && !lines[index].trim().starts_with(fence) {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            blocks.push(Block::Code { lang, code });
            continue;
        }

        if let Some((level, rest)) = heading(line) {
            blocks.push(Block::Heading(level, parse_inline(rest)));
            index += 1;
            continue;
        }

        if is_rule(trimmed) {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }

        if trimmed.starts_with('>') {
            let mut text = String::new();
            while index < lines.len() && lines[index].trim().starts_with('>') {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(lines[index].trim().trim_start_matches('>').trim());
                index += 1;
            }
            blocks.push(Block::Quote(parse_inline(&text)));
            continue;
        }

        if let Some(item) = list_marker(line) {
            let ordered = item.0;
            let mut items = Vec::new();
            let mut current = item.1.to_string();
            index += 1;
            while index < lines.len() {
                let next = lines[index];
                if next.trim().is_empty() {
                    break;
                }
                if let Some((next_ordered, rest)) = list_marker(next) {
                    if next_ordered != ordered {
                        break;
                    }
                    items.push(parse_inline(&current));
                    current = rest.to_string();
                    index += 1;
                    continue;
                }
                if next.starts_with("  ") || next.starts_with('\t') {
                    current.push(' ');
                    current.push_str(next.trim());
                    index += 1;
                    continue;
                }
                break;
            }
            items.push(parse_inline(&current));
            blocks.push(Block::List { ordered, items });
            continue;
        }

        if trimmed.contains('|')
            && index + 1 < lines.len()
            && is_table_separator(lines[index + 1].trim())
        {
            let headers = split_row(trimmed);
            index += 2;
            let mut rows = Vec::new();
            while index < lines.len()
                && lines[index].contains('|')
                && !lines[index].trim().is_empty()
            {
                rows.push(split_row(lines[index].trim()));
                index += 1;
            }
            blocks.push(Block::Table { headers, rows });
            continue;
        }

        let mut text = String::new();
        while index < lines.len() {
            let next = lines[index];
            let next_trimmed = next.trim();
            if next_trimmed.is_empty()
                || next_trimmed.starts_with("```")
                || next_trimmed.starts_with("~~~")
                || heading(next).is_some()
                || is_rule(next_trimmed)
                || next_trimmed.starts_with('>')
                || list_marker(next).is_some()
            {
                break;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(next_trimmed);
            index += 1;
        }
        blocks.push(Block::Paragraph(parse_inline(&text)));
    }

    blocks
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if rest.is_empty() || !rest.starts_with(' ') {
        return None;
    }
    Some((hashes as u8, rest.trim()))
}

fn is_rule(trimmed: &str) -> bool {
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'))
}

fn list_marker(line: &str) -> Option<(bool, &str)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if indent > 6 {
        return None;
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            return Some((false, rest));
        }
    }
    let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &trimmed[digits..];
        if let Some(rest) = rest.strip_prefix(". ") {
            return Some((true, rest));
        }
        if let Some(rest) = rest.strip_prefix(") ") {
            return Some((true, rest));
        }
    }
    None
}

fn is_table_separator(line: &str) -> bool {
    let cells = split_row(line);
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let cell = cell.trim().trim_start_matches(':').trim_end_matches(':');
            !cell.is_empty() && cell.chars().all(|c| c == '-')
        })
}

fn split_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

pub fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut index = 0;
    let mut plain = String::new();

    let flush = |plain: &mut String, out: &mut Vec<Inline>| {
        if !plain.is_empty() {
            out.push(Inline::Text(std::mem::take(plain)));
        }
    };

    while index < chars.len() {
        let ch = chars[index];

        if ch == '`' {
            if let Some(end) = find_char(&chars, index + 1, '`') {
                flush(&mut plain, &mut out);
                out.push(Inline::Code(chars[index + 1..end].iter().collect()));
                index = end + 1;
                continue;
            }
        }

        if ch == '[' {
            if let Some(close) = find_char(&chars, index + 1, ']') {
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(paren) = find_char(&chars, close + 2, ')') {
                        flush(&mut plain, &mut out);
                        out.push(Inline::Link {
                            text: chars[index + 1..close].iter().collect(),
                            url: chars[close + 2..paren].iter().collect(),
                        });
                        index = paren + 1;
                        continue;
                    }
                }
            }
        }

        if ch == '*' || ch == '_' || ch == '~' {
            let double = index + 1 < chars.len() && chars[index + 1] == ch;
            let width = if double { 2 } else { 1 };
            let marker: String = std::iter::repeat(ch).take(width).collect();
            if let Some(end) = find_marker(&chars, index + width, ch, width) {
                let inner: String = chars[index + width..end].iter().collect();
                if !inner.trim().is_empty() {
                    flush(&mut plain, &mut out);
                    let span = match (ch, width) {
                        ('~', 2) => Inline::Strike(inner),
                        (_, 2) => Inline::Strong(inner),
                        _ => Inline::Emphasis(inner),
                    };
                    out.push(span);
                    index = end + width;
                    continue;
                }
            }
            plain.push_str(&marker);
            index += width;
            continue;
        }

        plain.push(ch);
        index += 1;
    }
    flush(&mut plain, &mut out);
    out
}

fn find_char(chars: &[char], from: usize, needle: char) -> Option<usize> {
    (from..chars.len()).find(|index| chars[*index] == needle)
}

fn find_marker(chars: &[char], from: usize, needle: char, width: usize) -> Option<usize> {
    if from >= chars.len() {
        return None;
    }
    let mut index = from;
    while index < chars.len() {
        if chars[index] == needle {
            if width == 1 && index + 1 < chars.len() && chars[index + 1] == needle {
                index += 2;
                continue;
            }
            return Some(index);
        }
        index += 1;
    }
    None
}

/// Small helper used by code blocks and previews.
pub fn is_code_block(lang: &str) -> bool {
    matches!(
        lang.to_ascii_lowercase().as_str(),
        "html" | "css" | "js" | "javascript" | "ts" | "typescript" | "tsx" | "jsx" | "rust" | "rs"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_heading_paragraph_and_code() {
        let blocks = parse("# Hello\n\nWorld **bold** and `code`.\n\n```rust\nfn main() {}\n```");
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[0],
            Block::Heading(1, vec![Inline::Text("Hello".into())])
        );
        match &blocks[1] {
            Block::Paragraph(spans) => {
                assert!(spans.contains(&Inline::Strong("bold".into())));
                assert!(spans.contains(&Inline::Code("code".into())));
            }
            other => panic!("unexpected {other:?}"),
        }
        match &blocks[2] {
            Block::Code { lang, code } => {
                assert_eq!(lang, "rust");
                assert_eq!(code, "fn main() {}");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_lists_quotes_rules_and_tables() {
        let source = "- one\n- two\n\n> quoted\n\n---\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
        let blocks = parse(source);
        assert!(matches!(blocks[0], Block::List { ordered: false, .. }));
        assert!(matches!(blocks[1], Block::Quote(_)));
        assert_eq!(blocks[2], Block::Rule);
        match &blocks[3] {
            Block::Table { headers, rows } => {
                assert_eq!(headers, &["A".to_string(), "B".to_string()]);
                assert_eq!(rows[0], vec!["1".to_string(), "2".to_string()]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn inline_links_and_strike() {
        let spans = parse_inline("a [site](https://example.com) ~~gone~~");
        assert!(spans.contains(&Inline::Link {
            text: "site".into(),
            url: "https://example.com".into()
        }));
        assert!(spans.contains(&Inline::Strike("gone".into())));
    }

    #[test]
    fn unterminated_markers_stay_text() {
        let spans = parse_inline("2 * 3 = 6 and **oops");
        assert_eq!(spans, vec![Inline::Text("2 * 3 = 6 and **oops".into())]);
    }
}
