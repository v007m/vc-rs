//! The mouse (D1594): the wheel moves as `↑` and `↓` do, a click on a tab chooses it, and a
//! click in the tab goes to its screen with the area the tab is drawn in, which hit-tests it
//! with the same layout its view draws with.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::Tui;
use crate::keymap::Gesture;
use crate::screen::Ask;
use crate::view;

impl Tui {
    /// Applies a mouse event on a terminal of `size`: what the screen asks for, if anything.
    pub fn mouse(&mut self, event: MouseEvent, size: Rect) -> Option<Ask> {
        match event.kind {
            MouseEventKind::ScrollDown => self.press(KeyEvent::from(KeyCode::Down)),
            MouseEventKind::ScrollUp => self.press(KeyEvent::from(KeyCode::Up)),
            MouseEventKind::Down(MouseButton::Left) => self.click(Position::new(event.column, event.row), size),
            _ => None,
        }
    }

    /// A click at `at`: on a tab it chooses the tab; in the tab, its screen has it. Nothing
    /// while the help is open.
    fn click(&mut self, at: Position, size: Rect) -> Option<Ask> {
        let [header, body, _] = view::areas(size);
        if self.help {
            return None;
        }
        if header.contains(at) {
            let tab = view::tab_at(self, header, at.x)?;
            return self.choose(tab);
        }
        if !body.contains(at) || self.current().is_some_and(crate::screen::Screen::typing) {
            return None;
        }
        self.screens.get_mut(self.tab).and_then(|screen| screen.input(&Gesture::Click { at, area: body }))
    }
}
