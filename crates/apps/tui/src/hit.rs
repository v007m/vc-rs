//! Mouse hit tests (D1626): which row of a bordered list a click lands on, from the pane's area
//! the view draws it in and the row it keeps in view, scrolled as the list scrolls.

use ratatui::layout::{Margin, Position, Rect};

/// The first of the rows shown when `room` rows fit: the chosen one last when it would be
/// below them, as a list scrolls with a fresh state each frame.
pub fn first_shown(chosen: Option<usize>, room: usize) -> usize {
    chosen.map_or(0, |chosen| chosen.saturating_add(1).saturating_sub(room))
}

/// The row of the bordered list drawn in `area` that `at` is on, counted from its first row,
/// when it keeps `chosen` in view below `header` rows of its own; `None` off its rows.
pub fn list_row(area: Rect, at: Position, (chosen, header): (Option<usize>, u16)) -> Option<usize> {
    let inner = area.inner(Margin::new(1, 1));
    let rows = Rect { y: inner.y.saturating_add(header), height: inner.height.saturating_sub(header), ..inner };
    if !rows.contains(at) {
        return None;
    }
    let room = usize::from(rows.height).max(1);
    Some(first_shown(chosen, room) + usize::from(at.y - rows.y))
}

#[cfg(test)]
mod tests {
    use ratatui::layout::{Position, Rect};

    use super::{first_shown, list_row};

    const PANE: Rect = Rect { x: 10, y: 5, width: 20, height: 6 };

    #[test]
    fn a_click_lands_on_the_row_drawn_there() {
        assert_eq!(list_row(PANE, Position::new(12, 6), (Some(0), 0)), Some(0));
        assert_eq!(list_row(PANE, Position::new(12, 9), (Some(0), 0)), Some(3));
        assert_eq!(list_row(PANE, Position::new(12, 7), (Some(0), 1)), Some(0), "below a header row");
    }

    #[test]
    fn borders_headers_and_the_world_outside_are_no_row() {
        for at in [Position::new(10, 6), Position::new(12, 5), Position::new(12, 10), Position::new(40, 6)] {
            assert_eq!(list_row(PANE, at, (None, 0)), None, "{at:?}");
        }
        assert_eq!(list_row(PANE, Position::new(12, 6), (None, 1)), None, "the header");
    }

    #[test]
    fn a_scrolled_list_counts_from_its_first_row_shown() {
        assert_eq!(first_shown(Some(9), 4), 6);
        assert_eq!(first_shown(Some(2), 4), 0);
        assert_eq!(list_row(PANE, Position::new(12, 6), (Some(9), 0)), Some(6));
    }
}
