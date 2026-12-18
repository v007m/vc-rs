//! What the model checks look for in each file's templates, found in one walk of its pieces:
//! the asking pipe calls, CEL included, for [`asks`](super::asks) (D1448), and the reads of a
//! response's answer parts and token timings outside CEL, for [`ai_reads`](super::ai_reads)
//! (D1175) and [`agent_loop`](super::agent_loop) (D1371).

use std::collections::HashSet;
use std::ops::Range;

use vc_model::{PipeCall, Reference, SourceSpan};
use vc_template::PipeRegistry;

use super::ai_reads::answer_part;
use super::project::{Project, Source};
use super::uses::piece_refs;
use crate::parts::Piece;

/// What one file's templates hold.
#[derive(Default)]
pub struct TemplateReads<'a> {
    /// Its asking pipe calls, once each, in file order.
    pub asking: Vec<&'a PipeCall>,
    /// Its reads of an answer part or a token timing outside CEL, in file order, each with the
    /// byte range of the piece that holds it.
    answers: Vec<(Range<usize>, &'a Reference)>,
}

/// The [`TemplateReads`] of each of `project`'s sources, in the order of `project.sources`.
pub fn of<'a>(project: &Project<'a>) -> Vec<TemplateReads<'a>> {
    let pipes = PipeRegistry::builtin();
    project.sources.iter().map(|source| TemplateReads::of(&pipes, source)).collect()
}

impl<'a> TemplateReads<'a> {
    fn of(pipes: &PipeRegistry, source: &Source<'a>) -> Self {
        let (mut reads, mut seen, mut references) = (Self::default(), HashSet::new(), Vec::new());
        let root = source.root.span.byte_range();
        let placed = source.placed_pieces().filter(|(range, _)| root.contains(&range.start) && range.end <= root.end);
        for (range, piece) in placed {
            references.clear();
            piece_refs(piece, &mut references);
            let asks = |call: &&PipeCall| pipes.get(&call.name).is_some_and(|def| def.asks) && seen.insert(call.span);
            reads.asking.extend(references.iter().flat_map(|reference| &reference.pipes).filter(asks));
            if !matches!(piece, Piece::Cel(_)) {
                let answers = references.iter().filter(|reference| answer_part(reference).is_some());
                reads.answers.extend(answers.map(|reference| (range.clone(), *reference)));
            }
        }
        reads
    }

    /// The answer reads in the pieces inside `span`, as [`Source::pieces`] picks them.
    pub fn answers_in(&self, span: SourceSpan) -> impl Iterator<Item = &'a Reference> + '_ {
        let within = span.byte_range();
        let inside = move |piece: &Range<usize>| within.contains(&piece.start) && piece.end <= within.end;
        self.answers.iter().filter(move |(piece, _)| inside(piece)).map(|(_, reference)| *reference)
    }
}
