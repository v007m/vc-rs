use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use super::{Depth, Palette, Theme, nearest};
use crate::theme;

/// A one-row buffer: a passed mark, then a chosen cell.
fn drawn() -> Buffer {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 1));
    buffer.set_string(0, 0, "✓", theme::PASS);
    buffer.set_string(1, 0, "x", theme::SELECTED);
    buffer
}

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
}

#[test]
fn the_default_theme_leaves_the_frame_as_drawn() {
    let mut buffer = drawn();
    Theme::default().repaint(&mut buffer);
    assert_eq!(buffer, drawn());
}

#[test]
fn light_swaps_each_dark_colour_for_its_light_one() {
    let mut buffer = drawn();
    Theme { palette: Palette::Light, depth: Depth::TrueColor }.repaint(&mut buffer);
    assert_eq!(buffer.content[0].fg, Color::Rgb(0x2E, 0x9A, 0x68));
    assert_eq!(buffer.content[1].bg, Color::Rgb(0xEC, 0xEA, 0xF4));
}

#[test]
fn no_color_keeps_marks_and_modifiers_and_reverses_the_chosen_row() {
    let mut buffer = drawn();
    Theme { palette: Palette::Dark, depth: Depth::Plain }.repaint(&mut buffer);
    assert_eq!((buffer.content[0].symbol(), buffer.content[0].fg), ("✓", Color::Reset));
    let chosen = &buffer.content[1];
    assert_eq!((chosen.fg, chosen.bg), (Color::Reset, Color::Reset));
    assert!(chosen.modifier.contains(Modifier::BOLD | Modifier::REVERSED));
}

#[test]
fn indexed_takes_the_nearest_xterm_colour() {
    let mut buffer = drawn();
    Theme { palette: Palette::Dark, depth: Depth::Indexed }.repaint(&mut buffer);
    assert!(matches!(buffer.content[0].fg, Color::Indexed(_)));
    assert_eq!(nearest([255, 0, 0]), 196);
    assert_eq!(nearest([0, 0, 0]), 16);
    assert_eq!(nearest([128, 128, 128]), 244);
    assert_eq!(nearest([0x25, 0x26, 0x2B]), 235);
}

#[test]
fn the_environment_picks_the_depth() {
    assert_eq!(Depth::from_env(env(&[("COLORTERM", "truecolor")])), Depth::TrueColor);
    assert_eq!(Depth::from_env(env(&[("COLORTERM", "24bit")])), Depth::TrueColor);
    assert_eq!(Depth::from_env(env(&[])), Depth::Indexed);
    assert_eq!(Depth::from_env(env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])), Depth::Plain);
    assert_eq!(Depth::from_env(env(&[("NO_COLOR", "")])), Depth::Indexed, "an empty NO_COLOR is not set");
}

#[test]
fn palettes_are_named_as_the_flag_names_them() {
    assert_eq!((Palette::named("dark"), Palette::named(" light ")), (Some(Palette::Dark), Some(Palette::Light)));
    assert_eq!(Palette::named("solarized"), None);
}
