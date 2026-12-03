//! A document that parses, where it is written, and the operation it picks.

use std::ops::Range;

use vc_model::{SourceFiles, SourceSpan};
use vc_parser::{GraphqlDocument, GraphqlOperation, Node};

use super::Origin;
use super::spans::{exact_span, file_span};
use crate::link::Source;

/// A document that parses, and where it is written.
pub struct Written<'d> {
    /// Where it is written.
    pub origin: Origin,
    /// Its text.
    pub text: &'d str,
    /// What it holds.
    pub parsed: &'d GraphqlDocument,
    pub(super) files: &'d SourceFiles,
}

/// Why an api's `operationName` picks no operation of its document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unpicked {
    /// The document holds no operation.
    Empty,
    /// It holds several, and no `operationName` names one.
    Several,
    /// No operation has the name.
    Unknown,
    /// More than one operation has the name.
    Twice,
}

impl Written<'_> {
    /// Where its bytes `at` are, exactly: in its file, or in the YAML of the inline `query` of
    /// `source` when they can be placed there.
    pub fn spot(&self, (source, query): (&Source<'_>, &Node), at: &Range<usize>) -> Option<SourceSpan> {
        match self.origin {
            Origin::Inline(_) => exact_span(self.files, (source, query), at),
            Origin::File(id) => self.files.get(id).map(|file| file_span(id, &file.text, at)),
        }
    }

    /// The operation `name` picks, else the document's only one (D346).
    ///
    /// # Errors
    ///
    /// Why it picks none.
    pub fn pick(&self, name: Option<&str>) -> Result<&GraphqlOperation, Unpicked> {
        let operations = &self.parsed.operations;
        if operations.is_empty() {
            return Err(Unpicked::Empty);
        }
        let Some(name) = name else {
            return match operations.as_slice() {
                [one] => Ok(one),
                _ => Err(Unpicked::Several),
            };
        };
        let mut named = operations.iter().filter(|operation| operation.name.as_deref() == Some(name));
        let first = named.next().ok_or(Unpicked::Unknown)?;
        named.next().map_or(Ok(first), |_| Err(Unpicked::Twice))
    }
}
