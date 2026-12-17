//! Tests for the semantic colour tokens shared by every view.

use createcode::model::ansi::AnsiColor;
use createcode::ui::theme;

fn luminance(color: iced::Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

#[test]
fn light_and_dark_tokens_are_marked_and_differ() {
    let light = theme::light();
    let dark = theme::dark();
    assert!(!light.dark);
    assert!(dark.dark);
    assert!(luminance(light.canvas) > luminance(dark.canvas));
    assert!(luminance(light.ink) < luminance(dark.ink));
    assert_ne!(light.card, light.canvas);
    assert_ne!(dark.card, dark.canvas);
}

#[test]
fn canvas_and_accent_match_the_web_palette() {
    let light = theme::light();
    assert!((light.canvas.r - 246.0 / 255.0).abs() < 1e-6);
    assert!((light.canvas.g - 246.0 / 255.0).abs() < 1e-6);
    assert!((light.canvas.b - 248.0 / 255.0).abs() < 1e-6);
    assert!((light.accent.r - 52.0 / 255.0).abs() < 1e-6);
    assert!((light.accent.g - 120.0 / 255.0).abs() < 1e-6);
    assert!((light.accent.b - 214.0 / 255.0).abs() < 1e-6);

    let dark = theme::dark();
    assert!((dark.canvas.r - 34.0 / 255.0).abs() < 1e-6);
    assert!((dark.canvas.g - 34.0 / 255.0).abs() < 1e-6);
    assert!((dark.canvas.b - 38.0 / 255.0).abs() < 1e-6);
    assert!((dark.accent.r - 62.0 / 255.0).abs() < 1e-6);
}

#[test]
fn semantic_colours_are_all_distinct_in_both_themes() {
    let light = theme::light();
    let dark = theme::dark();
    for set in [
        (light.success, light.warning, light.danger),
        (dark.success, dark.warning, dark.danger),
    ] {
        assert_ne!(set.0, set.1);
        assert_ne!(set.1, set.2);
        assert_ne!(set.0, set.2);
    }
    for set in [
        (
            light.syn_keyword,
            light.syn_string,
            light.syn_number,
            light.syn_title,
            light.syn_attr,
        ),
        (
            dark.syn_keyword,
            dark.syn_string,
            dark.syn_number,
            dark.syn_title,
            dark.syn_attr,
        ),
    ] {
        let colours = [set.0, set.1, set.2, set.3, set.4];
        for (index, left) in colours.iter().enumerate() {
            for right in colours.iter().skip(index + 1) {
                assert_ne!(left, right);
            }
        }
    }
}

#[test]
fn alpha_preserves_channels_and_sets_opacity() {
    let color = theme::light().accent;
    let faded = theme::alpha(color, 0.25);
    assert_eq!(faded.r, color.r);
    assert_eq!(faded.g, color.g);
    assert_eq!(faded.b, color.b);
    assert!((faded.a - 0.25).abs() < 1e-6);
}

#[test]
fn mix_blends_towards_the_target() {
    let light = theme::light();
    let mixed = theme::mix(light.canvas, light.ink, 1.0);
    assert!((mixed.r - light.ink.r).abs() < 1e-6);
    assert!((mixed.g - light.ink.g).abs() < 1e-6);
    assert!((mixed.b - light.ink.b).abs() < 1e-6);
    let midpoint = theme::mix(light.canvas, light.ink, 0.5);
    assert!(midpoint.r > light.canvas.r.min(light.ink.r));
    assert!(midpoint.r < light.canvas.r.max(light.ink.r));
}

#[test]
fn syntax_colours_are_reachable_by_name() {
    let t = theme::light();
    assert_eq!(theme::code_color(t, "keyword"), t.syn_keyword);
    assert_eq!(theme::code_color(t, "string"), t.syn_string);
    assert_eq!(theme::code_color(t, "number"), t.syn_number);
    assert_eq!(theme::code_color(t, "title"), t.syn_title);
    assert_eq!(theme::code_color(t, "attr"), t.syn_attr);
    assert_eq!(theme::code_color(t, "unknown"), t.ink);
}

#[test]
fn ansi_colours_are_distinct_and_theme_aware() {
    let light = theme::light();
    let red = theme::ansi_color(light, AnsiColor::Red);
    let green = theme::ansi_color(light, AnsiColor::Green);
    let blue = theme::ansi_color(light, AnsiColor::Blue);
    assert_ne!(red, green);
    assert_ne!(green, blue);
    assert_ne!(red, blue);
    let indexed = theme::ansi_color(light, AnsiColor::Indexed(196));
    let rgb = theme::ansi_color(light, AnsiColor::Rgb(10, 20, 30));
    assert_ne!(indexed, rgb);

    let dark = theme::dark();
    assert_ne!(
        theme::ansi_color(light, AnsiColor::Green),
        theme::ansi_color(dark, AnsiColor::Green)
    );
}
