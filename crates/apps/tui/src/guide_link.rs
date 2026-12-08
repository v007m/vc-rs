//! Links on file names in the guide (`vc guide`, D985): while the right pane's title names the
//! step's file, the title is an OSC 8 `file://` link that a terminal can open. The link is
//! written over the cells ratatui drew, after each draw, so its widths and the snapshot tests
//! never see an escape. It is off when `NO_COLOR` is set or stdout is not a terminal.

use std::ffi::OsStr;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Attribute, Print, ResetColor, SetAttribute, SetStyle};
use ratatui::backend::IntoCrossterm;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Ends a link.
const CLOSE: &str = "\x1b]8;;\x1b\\";

/// Whether links are written, given `NO_COLOR`'s value and whether stdout is a terminal.
pub fn wanted(no_color: Option<&OsStr>, terminal: bool) -> bool {
    terminal && no_color.is_none_or(OsStr::is_empty)
}

/// Whether this process writes links.
pub fn wanted_here() -> bool {
    wanted(std::env::var_os("NO_COLOR").as_deref(), io::stdout().is_terminal())
}

/// The `file://` URL of `path` under `root`, each byte but the unreserved ones, `/` and `:`
/// escaped.
pub fn file_url(root: &Path, path: &str) -> String {
    let text = root.join(path).to_string_lossy().replace('\\', "/");
    let slash = if text.starts_with('/') { "" } else { "/" };
    let escaped: String = text.bytes().map(escape).collect();
    format!("file://{slash}{escaped}")
}

fn escape(byte: u8) -> String {
    if byte.is_ascii_alphanumeric() || b"-._~/:".contains(&byte) {
        char::from(byte).to_string()
    } else {
        format!("%{byte:02X}")
    }
}

/// The cells of the title the guide last linked, so a link that moves or goes is painted over.
#[derive(Debug)]
pub struct Linker {
    root: PathBuf,
    shown: Option<(Rect, String)>,
}

impl Linker {
    /// Links files under `root`.
    pub const fn new(root: PathBuf) -> Self {
        Self { root, shown: None }
    }

    /// What to write once `buffer` is drawn: the last link painted over without a link when
    /// `now` differs from it, then `now`'s cells as a link to its file. Written after every
    /// draw, as a redraw of the whole screen drops the link.
    ///
    /// # Errors
    ///
    /// Only when an escape cannot be written to memory.
    pub fn update(&mut self, buffer: &Buffer, now: Option<(Rect, String)>) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        if let Some((area, _)) = self.shown.take().filter(|shown| Some(shown) != now.as_ref()) {
            out.extend(paint(buffer, area, None)?);
        }
        if let Some((area, path)) = &now {
            out.extend(paint(buffer, *area, Some(&file_url(&self.root, path)))?);
        }
        self.shown = now;
        Ok(out)
    }
}

/// The cells of `area` in `buffer`, each in its own style, inside a link to `url` when given.
fn paint(buffer: &Buffer, area: Rect, url: Option<&str>) -> io::Result<Vec<u8>> {
    let area = area.intersection(buffer.area);
    let mut out = Vec::new();
    if area.is_empty() {
        return Ok(out);
    }
    queue!(out, MoveTo(area.x, area.y))?;
    if let Some(url) = url {
        queue!(out, Print(format!("\x1b]8;;{url}\x1b\\")))?;
    }
    for cell in area.positions().filter_map(|at| buffer.cell(at)) {
        queue!(out, SetAttribute(Attribute::Reset), SetStyle(cell.style().into_crossterm()), Print(cell.symbol()))?;
    }
    if url.is_some() {
        queue!(out, Print(CLOSE))?;
    }
    queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
    Ok(out)
}

#[cfg(test)]
#[path = "guide_link_tests.rs"]
mod tests;
