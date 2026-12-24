//! Themes (D1518, D1625): the light palette, 256 colours and `NO_COLOR` repaint the frame the
//! dark palette drew, leaving its text as it was.

mod support;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use support::{screen, tui};
use vc_tui::{Depth, Palette, Theme, Tui, TuiOptions};

const SIZE: (u16, u16) = (100, 20);

/// The UI painted in `theme`.
fn themed(palette: Palette, depth: Depth) -> Tui {
    let mut options = TuiOptions::new("shop", vec!["staging".to_owned()]);
    options.theme = Theme { palette, depth };
    Tui::new(options)
}

/// The cells `tui` draws.
fn cells(tui: &Tui) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
    terminal.draw(|frame| tui.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn every_theme_draws_the_same_text() {
    let dark = screen(&tui(), SIZE);
    for (palette, depth) in
        [(Palette::Light, Depth::TrueColor), (Palette::Dark, Depth::Indexed), (Palette::Light, Depth::Plain)]
    {
        assert_eq!(screen(&themed(palette, depth), SIZE), dark, "{palette:?} {depth:?}");
    }
}

#[test]
fn light_paints_the_mark_in_its_accent_on_its_background() {
    let buffer = cells(&themed(Palette::Light, Depth::TrueColor));
    let mark = &buffer[(0, 0)];
    assert_eq!((mark.symbol(), mark.fg, mark.bg), ("◆", Color::Rgb(0x6A, 0x55, 0xD8), Color::Rgb(0xFC, 0xFB, 0xFD)));
}

#[test]
fn without_truecolor_no_cell_keeps_a_24_bit_colour() {
    let buffer = cells(&themed(Palette::Dark, Depth::Indexed));
    let rgb = |colour: Color| matches!(colour, Color::Rgb(..));
    assert!(buffer.content.iter().all(|cell| !rgb(cell.fg) && !rgb(cell.bg)));
}

#[test]
fn no_color_shows_the_chosen_tab_reversed_and_nothing_coloured() {
    let buffer = cells(&themed(Palette::Dark, Depth::Plain));
    assert!(buffer.content.iter().all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset));
    assert!(buffer.content.iter().any(|cell| cell.modifier.contains(Modifier::REVERSED)), "the chosen tab");
}
