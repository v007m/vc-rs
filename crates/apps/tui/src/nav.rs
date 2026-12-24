//! A tab's view stack (D1561): `enter` pushes the view of what is chosen and `esc` pops back to
//! the one under it. The first view is never popped.

/// The views open in a tab, the one shown last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack<V> {
    first: V,
    above: Vec<V>,
}

impl<V> Stack<V> {
    /// A stack holding only `first`.
    pub const fn new(first: V) -> Self {
        Self { first, above: Vec::new() }
    }

    /// The view shown.
    pub fn top(&self) -> &V {
        self.above.last().unwrap_or(&self.first)
    }

    /// Opens `view` over the one shown.
    pub fn push(&mut self, view: V) {
        self.above.push(view);
    }

    /// Goes back to the view under the one shown; `false` when only the first is open.
    pub fn pop(&mut self) -> bool {
        self.above.pop().is_some()
    }

    /// Goes back to the first view.
    pub fn clear(&mut self) {
        self.above.clear();
    }
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
