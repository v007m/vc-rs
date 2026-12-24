//! The Run tab's keymaps (D1562): the tab's own keys, which work in every view, and each view's.
//! A view's table is read first, so a view may give a key a meaning of its own.

use crossterm::event::KeyCode;

use crate::keymap::{Binding, MOVE, PAGE};
use crate::run_screen::RunScreen;
use crate::screen::cursor_move;

/// The keys of every view of the Run tab, `x` first so a narrow footer keeps it.
pub const KEYMAP: [Binding<RunScreen>; 5] = [
    Binding { key: "x", label: "stop", codes: &[KeyCode::Char('x')], act: |screen, _| screen.stop() },
    Binding { key: "a", label: "run all", codes: &[KeyCode::Char('a')], act: |screen, _| screen.start_all() },
    Binding { key: "r", label: "rerun test", codes: &[KeyCode::Char('r')], act: |screen, _| screen.rerun_selected() },
    Binding { key: "R", label: "rerun failed", codes: &[KeyCode::Char('R')], act: |screen, _| screen.rerun_failed() },
    Binding { key: "f", label: "failures", codes: &[KeyCode::Char('f')], act: |screen, _| screen.toggle_failures() },
];

/// The keys of the tree of tests.
pub const TREE: [Binding<RunScreen>; 6] = [
    Binding { key: "↑↓", label: "move", codes: MOVE, act: |screen, key| screen.step(cursor_move(key.code)) },
    Binding { key: "⏎", label: "open", codes: &[KeyCode::Enter], act: |screen, _| screen.open() },
    Binding { key: "/", label: "filter", codes: &[KeyCode::Char('/')], act: |screen, _| screen.start_filter() },
    Binding { key: "space", label: "mark", codes: &[KeyCode::Char(' ')], act: |screen, _| screen.toggle_mark() },
    Binding { key: "s", label: "sort", codes: &[KeyCode::Char('s')], act: |screen, _| screen.cycle_sort() },
    Binding { key: "esc", label: "clear filter", codes: &[KeyCode::Esc], act: |screen, _| screen.clear_filter() },
];

/// The keys of the chosen test's view.
pub const TEST: [Binding<RunScreen>; 7] = [
    Binding { key: "esc", label: "back", codes: &[KeyCode::Esc], act: |screen, _| screen.back() },
    Binding { key: "↑↓", label: "step", codes: MOVE, act: |screen, key| screen.step_move(cursor_move(key.code)) },
    Binding { key: "⏎", label: "exchange", codes: &[KeyCode::Enter], act: |screen, _| screen.open() },
    Binding { key: "pgup/pgdn", label: "scroll", codes: PAGE, act: |screen, key| screen.page(key.code) },
    Binding { key: "d", label: "diffs", codes: &[KeyCode::Char('d')], act: |screen, _| screen.toggle_diffs() },
    Binding { key: "t", label: "transcript", codes: &[KeyCode::Char('t')], act: |screen, _| screen.open_transcript() },
    Binding {
        key: "←→",
        label: "cells",
        codes: &[KeyCode::Left, KeyCode::Right],
        act: |screen, key| screen.shift_cells(key.code == KeyCode::Right),
    },
];

/// The keys of the chosen step's exchange.
pub const EXCHANGE: [Binding<RunScreen>; 3] = [
    Binding { key: "esc", label: "back", codes: &[KeyCode::Esc], act: |screen, _| screen.back() },
    Binding { key: "c", label: "copy as curl", codes: &[KeyCode::Char('c')], act: |screen, _| screen.copy() },
    Binding { key: "pgup/pgdn", label: "scroll", codes: PAGE, act: |screen, key| screen.page(key.code) },
];

/// The keys of a conversation's Transcript view (D1570).
pub const TRANSCRIPT: [Binding<RunScreen>; 4] = [
    Binding { key: "esc", label: "back", codes: &[KeyCode::Esc], act: |screen, _| screen.back() },
    Binding {
        key: "↑↓",
        label: "row",
        codes: MOVE,
        act: |screen, key| screen.transcript_move(cursor_move(key.code), false),
    },
    Binding { key: "⏎", label: "open tool", codes: &[KeyCode::Enter], act: |screen, _| screen.toggle_row() },
    Binding {
        key: "pgup/pgdn",
        label: "page",
        codes: PAGE,
        act: |screen, key| screen.transcript_move(Some(key.code == KeyCode::PageDown), true),
    },
];
