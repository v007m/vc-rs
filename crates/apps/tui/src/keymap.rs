//! Keymaps: each screen's keys as one table of bindings, which the dispatch, the footer and the
//! help all read, so a key cannot do one thing and be listed as another (D1562).

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};

use crate::screen::Ask;

/// A key and what it does, as the footer and the help list it: `("enter", "explain")`.
pub type KeyHelp = (&'static str, &'static str);

/// A titled group of keys, as the help lists them: a view's, a tab's (D1595).
pub type KeyGroup = (&'static str, Vec<KeyHelp>);

/// What a binding does to its screen `S` when one of its keys is pressed; what it asks of the
/// engine, if anything. The key is handed on, for a binding of several keys.
pub type Act<S> = fn(&mut S, KeyEvent) -> Option<Ask>;

/// One row of a keymap: the keys that do it, how the footer and help name them, and what they do.
pub struct Binding<S> {
    /// The keys, as the footer and help show them: `↑↓`, `enter`.
    pub key: &'static str,
    /// What they do: `move`, `explain`.
    pub label: &'static str,
    /// The key codes that set it off; the first binding listing a code takes it.
    pub codes: &'static [KeyCode],
    /// What it does.
    pub act: Act<S>,
}

/// What the shell hands a screen: a key pressed, or a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// A key pressed.
    Key(KeyEvent),
    /// A left click at `at`, on the tab drawn in `area` (D1594).
    Click {
        /// Where, on the terminal.
        at: Position,
        /// The area the tab's screen is drawn in.
        area: Rect,
    },
}

/// The binding of `table` that `code` sets off, when one does.
pub fn find<S>(table: &[Binding<S>], code: KeyCode) -> Option<&Binding<S>> {
    table.iter().find(|binding| binding.codes.contains(&code))
}

/// Applies `key` to `screen` through `table`: what the binding it sets off asks for, nothing when
/// no binding takes it.
pub fn dispatch<S>(table: &[Binding<S>], screen: &mut S, key: KeyEvent) -> Option<Ask> {
    find(table, key.code).and_then(|binding| (binding.act)(screen, key))
}

/// The footer's and help's rows for `table`, in its order.
pub fn helps<S>(table: &[Binding<S>]) -> Vec<KeyHelp> {
    table.iter().map(|binding| (binding.key, binding.label)).collect()
}

/// The cursor keys, `↑↓` with `j` and `k`.
pub const MOVE: &[KeyCode] = &[KeyCode::Up, KeyCode::Down, KeyCode::Char('j'), KeyCode::Char('k')];
/// The page keys, `pgup` and `pgdn`.
pub const PAGE: &[KeyCode] = &[KeyCode::PageUp, KeyCode::PageDown];

#[cfg(test)]
#[path = "keymap_tests.rs"]
mod tests;

/// The keys of `groups` in order, as the footer lists them.
pub fn flat(groups: &[KeyGroup]) -> Vec<KeyHelp> {
    groups.iter().flat_map(|(_, keys)| keys.iter().copied()).collect()
}
