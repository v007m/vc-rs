//! A small YAML tree for the guide's lesson files: maps, lists and scalars, each scalar kept as
//! its text. The lessons are built into the binary, so the tree is only as rich as they need.

use saphyr_parser::{Event, Parser};

/// A YAML value: a scalar's text, a list or a map, in written order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Yaml {
    /// A scalar, as written: `true` and `2` stay text.
    Text(String),
    /// A sequence.
    List(Vec<Self>),
    /// A mapping, its keys in written order.
    Map(Vec<(String, Self)>),
}

impl Yaml {
    /// The tree `text` holds.
    ///
    /// # Errors
    ///
    /// Why `text` is not YAML the guide reads: a syntax error with its line, an alias, a key
    /// that is not a scalar, or no document at all.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut tree = Tree::default();
        let mut parser = Parser::new_from_str(text);
        while let Some(next) = parser.next_event() {
            let (event, _) = next.map_err(|error| format!("{} (line {})", error.info(), error.marker().line()))?;
            tree.event(event)?;
        }
        tree.done.ok_or_else(|| "it holds no YAML document".to_owned())
    }

    /// The value under `key` in a map; `None` in anything else.
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.entries().iter().find(|(name, _)| name == key).map(|(_, value)| value)
    }

    /// A scalar's text; `None` for a list or map.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::List(_) | Self::Map(_) => None,
        }
    }

    /// A map's entries; empty for anything else.
    pub fn entries(&self) -> &[(String, Self)] {
        match self {
            Self::Map(entries) => entries,
            Self::Text(_) | Self::List(_) => &[],
        }
    }
}

/// A collection still open while the events are read: a list, or a map with the key waiting
/// for its value.
enum Open {
    List(Vec<Yaml>),
    Map(Vec<(String, Yaml)>, Option<String>),
}

/// The tree built from the parser's events.
#[derive(Default)]
struct Tree {
    open: Vec<Open>,
    done: Option<Yaml>,
}

impl Tree {
    fn event(&mut self, event: Event<'_>) -> Result<(), String> {
        match event {
            Event::Scalar(text, ..) => self.value(Yaml::Text(text.into_owned())),
            Event::MappingStart(..) => {
                self.open.push(Open::Map(Vec::new(), None));
                Ok(())
            }
            Event::SequenceStart(..) => {
                self.open.push(Open::List(Vec::new()));
                Ok(())
            }
            Event::MappingEnd | Event::SequenceEnd => self.close(),
            Event::Alias(_) => Err("anchors and aliases are not read".to_owned()),
            _ => Ok(()),
        }
    }

    fn close(&mut self) -> Result<(), String> {
        match self.open.pop() {
            Some(Open::List(items)) => self.value(Yaml::List(items)),
            Some(Open::Map(entries, _)) => self.value(Yaml::Map(entries)),
            None => Ok(()),
        }
    }

    /// Puts `value` where it belongs: into the open list, as the open map's key or the value
    /// for its key, or as the document.
    fn value(&mut self, value: Yaml) -> Result<(), String> {
        match self.open.last_mut() {
            None => self.done = Some(value),
            Some(Open::List(items)) => items.push(value),
            Some(Open::Map(entries, key)) => match (key.take(), value) {
                (Some(name), value) => entries.push((name, value)),
                (None, Yaml::Text(name)) => *key = Some(name),
                (None, _) => return Err("a map key must be a scalar".to_owned()),
            },
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "guide_yaml_tests.rs"]
mod tests;
