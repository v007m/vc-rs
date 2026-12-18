//! A rubric file, `rubrics/<name>.yaml` (D1236–D1239): its keys, for the editors' schema. The
//! parser's `read_rubric` checks a rubric; this shape only describes it.

use vc_model::RubricInput;

use super::types;
use super::types::{Shape, Ty};

/// The inputs a rubric may read, in [`RubricInput::ALL`] order.
const INPUTS: &[&str] = &[
    RubricInput::Question.key(),
    RubricInput::Conversation.key(),
    RubricInput::Answer.key(),
    RubricInput::Contexts.key(),
    RubricInput::Reference.key(),
];

/// The kinds of output a rubric's judge gives.
const OUTPUTS: &[&str] = &["passFail", "labels", "scale"];

/// A verdict: a word, or a scale's number.
const VERDICT: Ty = Ty::Either(&[Ty::Text, Ty::Int]);

shape! {
    /// A whole rubric file.
    rubric_file = Shape::new("rubricFile", "A rubric a `judge` score grades against: who the judge is, what passes, and the verdicts it gives", &[
        types::key("name", Ty::Text).doc("A readable name").example("Support tone"),
        types::key("needs", Ty::List(&Ty::Enum(INPUTS))).default("[answer]")
            .doc("The inputs the judge reads; `answer` is always among them").example("[question, answer]"),
        types::key("output", Ty::Obj(output)).required().doc("The verdicts the judge may give, and the score of each"),
        types::key("system", Ty::Text).required().doc("Who the judge is: the start of its prompt")
            .example("You grade replies from a customer-support assistant."),
        types::key("criteria", Ty::Text).required().doc("What passes and what fails")
            .example("Pass when the reply is polite and plain."),
        types::key("steps", Ty::List(&Ty::Text)).doc("Evaluation steps the judge follows, in order")
            .example("[Read the reply once for its tone.]"),
        types::key("examples", Ty::List(&Ty::Obj(example))).doc("Graded examples the judge is shown first"),
    ])
}

shape! {
    /// `output`: the verdicts.
    output = Shape::new("rubricOutput", "The verdicts a judge gives: `pass` or `fail`, labels with scores, or a whole-number scale", &[
        types::key("kind", Ty::Enum(OUTPUTS)).required().doc("`passFail`, `labels` or `scale`").example("passFail"),
        types::key("labels", Ty::List(&Ty::Obj(label))).doc("`labels`: two or more words, each with its score"),
        types::key("min", Ty::Int).doc("`scale`: the lowest verdict").example("1"),
        types::key("max", Ty::Int).doc("`scale`: the highest verdict, at most ten above `min`").example("5"),
    ])
}

shape! {
    /// One of a `labels` output's words.
    label = Shape::new("rubricLabel", "A verdict word and its score", &[
        types::key("word", Ty::Text).required().doc("The word: lower case, not `unknown`").example("partial"),
        types::key("score", Ty::Value).required().doc("Its score, from 0 to 1").example("0.5"),
    ])
}

shape! {
    /// One graded example.
    example = Shape::new("rubricExample", "A graded example: the inputs the rubric needs, the verdict, and why", &[
        types::key("question", Ty::Text).doc("The question, when the rubric needs it"),
        types::key("conversation", Ty::Text).doc("The conversation's turns as text, when the rubric needs them"),
        types::key("answer", Ty::Text).doc("The answer graded").example("Your refund is on its way."),
        types::key("contexts", Ty::Text).doc("The documents the answer drew on, when the rubric needs them"),
        types::key("reference", Ty::Text).doc("The right answer, when the rubric needs it"),
        types::key("verdict", VERDICT).required().doc("The verdict the judge should reach").example("pass"),
        types::key("critique", Ty::Text).doc("Why").example("Polite and plain."),
    ])
}
