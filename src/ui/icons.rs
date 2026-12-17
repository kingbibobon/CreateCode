//! Lucide glyphs, taken from the bundled `iced_fonts` font.
//!
//! Icons are plain `Text` widgets so they inherit the usual colour and size
//! controls.  The codepoints match `lucide.ttf` prop names; symbols Lucide has
//! no glyph for (plus, close, minus, ellipsis) are ordinary characters.

use iced::widget::{text, Text};
use iced::Font;

pub const FONT: Font = iced_fonts::LUCIDE_FONT;

pub const SEARCH: char = '\u{E155}';
pub const SETTINGS: char = '\u{E158}';
pub const FOLDER: char = '\u{E0DB}';
pub const FOLDER_OPEN: char = '\u{E247}';
pub const FOLDER_PLUS: char = '\u{E0DD}';
pub const SPARKLES: char = '\u{E417}';
pub const ROCKET: char = '\u{E286}';
pub const SEND: char = '\u{E156}';
pub const SLIDERS_HORIZONTAL: char = '\u{E29A}';
pub const TERMINAL: char = '\u{E185}';
pub const SQUARE_TERMINAL: char = '\u{E20A}';
pub const ARROW_UP: char = '\u{E04E}';
pub const ARROW_DOWN: char = '\u{E046}';
pub const ARROW_LEFT: char = '\u{E04C}';
pub const ARROW_RIGHT: char = '\u{E04D}';
pub const CHEVRON_RIGHT: char = '\u{E073}';
pub const CHEVRON_DOWN: char = '\u{E071}';
pub const CHEVRON_LEFT: char = '\u{E072}';
pub const CHEVRON_UP: char = '\u{E074}';
pub const PANEL_LEFT: char = '\u{E12E}';
pub const SQUARE_PEN: char = '\u{E176}';
pub const MOON: char = '\u{E122}';
pub const SUN: char = '\u{E17C}';
pub const PLUG: char = '\u{E383}';
pub const PACKAGE: char = '\u{E12D}';
pub const BOT: char = '\u{E1BB}';
pub const FILE_TEXT: char = '\u{E0D0}';
pub const FILE_PLUS: char = '\u{E0CD}';
pub const FILE_PLUS_2: char = '\u{E0CE}';
pub const FILE_PEN: char = '\u{E322}';
pub const FILE_PEN_LINE: char = '\u{E323}';
pub const FILE_DIFF: char = '\u{E31A}';
pub const FILE_CODE: char = '\u{E0C7}';
pub const FOLDER_TREE: char = '\u{E340}';
pub const GLOBE: char = '\u{E0EC}';
pub const GIT_BRANCH: char = '\u{E0E6}';
pub const GIT_COMMIT: char = '\u{E0E7}';
pub const LIST_CHECKS: char = '\u{E1D0}';
pub const LIST: char = '\u{E10C}';
pub const CIRCLE_HELP: char = '\u{E082}';
pub const WRENCH: char = '\u{E1B1}';
pub const TRIANGLE_ALERT: char = '\u{E193}';
pub const CIRCLE_ALERT: char = '\u{E07B}';
pub const CHECK: char = '\u{E070}';
pub const COPY: char = '\u{E0A2}';
pub const REFRESH_CW: char = '\u{E149}';
pub const SETTINGS_2: char = '\u{E245}';
pub const PENCIL: char = '\u{E1F9}';
pub const TRASH_2: char = '\u{E18E}';
pub const DOWNLOAD: char = '\u{E0B6}';
pub const KEY_ROUND: char = '\u{E4A8}';
pub const GAMEPAD_2: char = '\u{E0E3}';
pub const LAYOUT_TEMPLATE: char = '\u{E207}';
pub const BUG: char = '\u{E20C}';
pub const MESSAGE_SQUARE: char = '\u{E11B}';
pub const CPU: char = '\u{E0AD}';
pub const DATABASE: char = '\u{E0B1}';
pub const INFO: char = '\u{E0FF}';
pub const SHIELD_CHECK: char = '\u{E1FF}';
pub const SHIELD_ALERT: char = '\u{E1FE}';
pub const LOCK: char = '\u{E10F}';
pub const PLAY: char = '\u{E140}';
pub const SQUARE: char = '\u{E16B}';
pub const PAUSE: char = '\u{E132}';
pub const CIRCLE_CHECK: char = '\u{E226}';
pub const CIRCLE_X: char = '\u{E088}';
pub const CIRCLE_STOP: char = '\u{E087}';
pub const CIRCLE_PLAY: char = '\u{E085}';
pub const EXTERNAL_LINK: char = '\u{E0BD}';
pub const HARD_DRIVE: char = '\u{E0F1}';
pub const SAVE: char = '\u{E151}';
pub const SAVE_ALL: char = '\u{E414}';
pub const ROTATE_CW: char = '\u{E14D}';
pub const LOADER_CIRCLE: char = '\u{E10E}';
pub const EYE: char = '\u{E0BE}';
pub const EYE_OFF: char = '\u{E0BF}';
pub const CODE: char = '\u{E097}';
pub const BRACES: char = '\u{E36E}';
pub const ZAP: char = '\u{E1B4}';
pub const BOOK_OPEN: char = '\u{E063}';
pub const STAR: char = '\u{E17A}';
pub const GAUGE: char = '\u{E1BF}';
pub const CLOUD: char = '\u{E08C}';
pub const CLOUD_UPLOAD: char = '\u{E095}';
pub const ACTIVITY: char = '\u{E038}';
pub const CALENDAR: char = '\u{E067}';
pub const HASH: char = '\u{E0F3}';
pub const DOLLAR_SIGN: char = '\u{E0B5}';
pub const WAND_SPARKLES: char = '\u{E35B}';
pub const LAYOUT_DASHBOARD: char = '\u{E1C1}';
pub const COMMAND: char = '\u{E09E}';
pub const LINK: char = '\u{E108}';
pub const CLIPBOARD: char = '\u{E089}';
pub const MENU: char = '\u{E119}';
pub const FILE: char = '\u{E0C4}';
pub const ARCHIVE: char = '\u{E045}';
pub const BOX: char = '\u{E065}';
pub const PUZZLE: char = '\u{E29C}';
pub const IMAGE: char = '\u{E0FA}';
pub const PAPERCLIP: char = '\u{E131}';
pub const UPLOAD: char = '\u{E19E}';
pub const MAXIMIZE_2: char = '\u{E117}';
pub const MINIMIZE_2: char = '\u{E11F}';
pub const CIRCLE: char = '\u{E07A}';
pub const DOT: char = '\u{E454}';
pub const CLOCK: char = '\u{E24B}';
pub const FUNNEL: char = '\u{E0E0}';
pub const ELLIPSIS: char = '\u{E0BB}';
pub const CHEVRONS_UP_DOWN: char = '\u{E211}';
pub const HISTORY: char = '\u{E1F5}';
pub const USER: char = '\u{E19F}';
pub const CIRCLE_USER: char = '\u{E466}';
pub const KEY: char = '\u{E103}';
pub const PANEL_LEFT_CLOSE: char = '\u{E21C}';
pub const PANEL_LEFT_OPEN: char = '\u{E21D}';
pub const WRAP_TEXT: char = '\u{E248}';
pub const LIST_ORDERED: char = '\u{E1D1}';
pub const QUOTE: char = '\u{E239}';
pub const TABLE: char = '\u{E181}';
pub const BOOKMARK: char = '\u{E064}';
pub const TAGS: char = '\u{E360}';
pub const LAYOUT_GRID: char = '\u{E105}';
pub const COLUMNS_2: char = '\u{E09C}';
pub const CIRCLE_ARROW_UP: char = '\u{E07F}';
pub const SQUARE_ARROW_UP: char = '\u{E42F}';
pub const SQUARE_CHECK: char = '\u{E55E}';
pub const CORNER_DOWN_LEFT: char = '\u{E0A5}';

pub const PLUS: char = '+';
pub const CLOSE: char = '\u{00D7}';
pub const MINUS: char = '\u{2212}';
pub const MORE: char = '\u{22EF}';

/// A Lucide icon as a text widget.  Colours and width are set by the caller.
pub fn icon<'a>(glyph: char, size: f32) -> Text<'a> {
    text(glyph).font(FONT).size(size)
}

pub fn small(glyph: char) -> Text<'static> {
    icon(glyph, 14.0)
}
