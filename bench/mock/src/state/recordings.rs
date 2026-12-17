use std::collections::VecDeque;

use crate::recorded::Recorded;

/// The most requests kept; the oldest goes first.
const KEPT: usize = 256;

/// The last [`KEPT`] requests the LLM routes received, oldest first.
#[derive(Default)]
pub struct Recordings {
    items: VecDeque<Recorded>,
}

impl Recordings {
    pub fn push(&mut self, recorded: Recorded) {
        if self.items.len() == KEPT {
            drop(self.items.pop_front());
        }
        self.items.push_back(recorded);
    }

    /// The requests kept, oldest first; only those on `route` when it is given.
    pub fn list(&self, route: Option<&str>) -> Vec<Recorded> {
        self.items.iter().filter(|recorded| route.is_none_or(|route| recorded.route == route)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{KEPT, Recordings};
    use crate::recorded::Recorded;

    fn recorded(route: &str, n: usize) -> Recorded {
        Recorded { route: route.to_owned(), body: json!(n) }
    }

    #[test]
    fn keeps_the_last_requests_oldest_first_and_filters_by_route() {
        let mut recordings = Recordings::default();
        for n in 0..=KEPT {
            recordings.push(recorded(if n % 2 == 0 { "POST /a" } else { "POST /b" }, n));
        }
        let all = recordings.list(None);
        assert_eq!((all.len(), all.first().map(|first| first.body.clone())), (KEPT, Some(json!(1))));
        assert!(recordings.list(Some("POST /b")).iter().all(|recorded| recorded.route == "POST /b"));
        assert_eq!(recordings.list(Some("POST /c")), []);
    }
}
