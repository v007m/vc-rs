//! The themes (D1518, D1593): every screen draws in the dark palette of `theme.rs`, and the
//! frame is then repainted in the palette and colour depth chosen, cell by cell. Light swaps
//! each dark colour for its light one; 256 colours takes the nearest xterm colour; `NO_COLOR`
//! drops the colours, keeping the marks and modifiers, and shows the chosen row reversed.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use crate::theme::{ACCENT, AMBER, BACKGROUND, BLUE, GREEN, HIGHLIGHT, LINE, MUTED, RED, TEXT};

/// The dark colours, in the order of [`LIGHT`].
const DARK: [Color; 10] = [BACKGROUND, TEXT, LINE, ACCENT, MUTED, HIGHLIGHT, GREEN, RED, AMBER, BLUE];

/// The light palette, colour for colour with [`DARK`].
const LIGHT: [Color; 10] = [
    Color::Rgb(0xFC, 0xFB, 0xFD),
    Color::Rgb(0x1F, 0x20, 0x24),
    Color::Rgb(0xD9, 0xD8, 0xDE),
    Color::Rgb(0x6A, 0x55, 0xD8),
    Color::Rgb(0x6B, 0x6E, 0x78),
    Color::Rgb(0xEC, 0xEA, 0xF4),
    Color::Rgb(0x2E, 0x9A, 0x68),
    Color::Rgb(0xD3, 0x44, 0x3D),
    Color::Rgb(0xB8, 0x73, 0x0E),
    Color::Rgb(0x2F, 0x6F, 0xD6),
];

/// The levels of the xterm 6×6×6 colour cube.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Which palette the screens are painted in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Palette {
    /// Strata dark, the default.
    #[default]
    Dark,
    /// Strata light.
    Light,
}

/// How many colours the terminal shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Depth {
    /// 24-bit colour (`COLORTERM=truecolor` or `24bit`).
    #[default]
    TrueColor,
    /// The xterm 256 colours.
    Indexed,
    /// None: `NO_COLOR` is set.
    Plain,
}

/// The theme `vc tui` paints in: a palette at a colour depth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::exhaustive_structs, reason = "built by vc-cli from --theme and the environment (D160)")]
pub struct Theme {
    /// The palette.
    pub palette: Palette,
    /// The colour depth.
    pub depth: Depth,
}

impl Palette {
    /// `dark` or `light`, as `--theme` and `tui.theme` name them.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name.trim() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

impl Depth {
    /// The depth the environment asks for: none when `NO_COLOR` is set to anything but empty,
    /// 24-bit when `COLORTERM` says `truecolor` or `24bit`, else 256 colours.
    #[must_use]
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Self {
        if env("NO_COLOR").is_some_and(|value| !value.is_empty()) {
            return Self::Plain;
        }
        match env("COLORTERM").as_deref().map(str::trim) {
            Some("truecolor" | "24bit") => Self::TrueColor,
            _ => Self::Indexed,
        }
    }
}

impl Theme {
    /// Repaints `buffer`, drawn in the dark palette, in this theme.
    pub fn repaint(self, buffer: &mut Buffer) {
        if self == Self::default() {
            return;
        }
        for cell in &mut buffer.content {
            if self.depth == Depth::Plain && cell.bg == HIGHLIGHT {
                cell.modifier.insert(Modifier::REVERSED);
            }
            cell.fg = self.colour(cell.fg);
            cell.bg = self.colour(cell.bg);
        }
    }

    /// `colour`, a dark one, in this theme.
    fn colour(self, colour: Color) -> Color {
        let colour = match self.palette {
            Palette::Dark => colour,
            Palette::Light => DARK.iter().position(|dark| *dark == colour).map_or(colour, |at| LIGHT[at]),
        };
        match (self.depth, colour) {
            (Depth::Plain, _) => Color::Reset,
            (Depth::Indexed, Color::Rgb(red, green, blue)) => Color::Indexed(nearest([red, green, blue])),
            _ => colour,
        }
    }
}

/// The xterm colour nearest `rgb`: from the 6×6×6 cube (16–231) or the grey ramp (232–255).
#[must_use]
pub fn nearest(rgb: [u8; 3]) -> u8 {
    let level = |value: u8| (0..6).min_by_key(|at| CUBE[*at].abs_diff(value)).unwrap_or(0);
    let [red, green, blue] = rgb.map(level);
    let cube = [CUBE[red], CUBE[green], CUBE[blue]];
    let mean = rgb.iter().map(|value| u32::from(*value)).sum::<u32>() / 3;
    let step = u8::try_from((mean.saturating_sub(8) / 10).min(23)).unwrap_or(23);
    let grey = 8 + 10 * step;
    if distance(rgb, [grey; 3]) < distance(rgb, cube) {
        return 232 + step;
    }
    u8::try_from(16 + 36 * red + 6 * green + blue).unwrap_or(16)
}

/// The squared distance between two colours.
fn distance(one: [u8; 3], other: [u8; 3]) -> u32 {
    one.iter().zip(other).map(|(a, b)| u32::from(a.abs_diff(b)).pow(2)).sum()
}

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
