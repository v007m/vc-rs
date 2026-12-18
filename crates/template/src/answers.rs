//! The seam for asking pipes (D1448): a pipe such as `paraphrase` needs a value only an outside
//! call gives, which a synchronous render cannot make. The run renders once collecting what is
//! asked, asks for it, and renders again with the answers.

use serde_json::Value;

/// One question an asking pipe puts: the pipe, its literal arguments and the value it applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Ask {
    /// The pipe's name: `paraphrase`.
    pub pipe: String,
    /// Its literal arguments, as written.
    pub args: Vec<Value>,
    /// The value it applies to.
    pub input: Value,
}

impl Ask {
    /// The question `pipe` puts about `input` with `args`.
    #[must_use]
    pub fn new(pipe: &str, args: &[Value], input: Value) -> Self {
        Self { pipe: pipe.to_owned(), args: args.to_vec(), input }
    }
}

/// Answers the questions asking pipes put. A render that collects them answers each with a
/// stand-in and records it; one that is answered gives what the run got back.
pub trait Answers {
    /// The answer to `ask`; `None` when it has none, which fails the pipe.
    fn answer(&self, ask: &Ask) -> Option<Value>;
}

/// No answers: every asking pipe fails. What a render gives where no call's request is made.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct NoAnswers;

impl Answers for NoAnswers {
    fn answer(&self, _: &Ask) -> Option<Value> {
        None
    }
}
