#![cfg(test)]

//! `rot13`, `leet`, `shuffleChoices` and `paraphrase` (D1448, D1455, D1457, D1458), rendered as
//! a run renders them, from real templates.

use std::sync::mpsc::{Receiver, Sender, channel};

use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{CelProgram, Part, Pos, Reference, ScalarSource, ScalarStyle, SourceFileId, SourceSpan, StringTable};
use vc_template::{
    Answers, Ask, Chance, NOT_ANSWERED, PipeRegistry, RenderError, Renderer, Resolve, ValueType, select,
};

struct Never;

impl Chance for Never {
    fn next_u64(&self) -> u64 {
        0
    }
}

/// `var.v` holds one value; asking pipes are answered as `answers` says.
struct Var<'a> {
    value: Value,
    answers: &'a dyn Answers,
}

impl Resolve for Var<'_> {
    fn resolve(&self, reference: &Reference) -> Result<Value, RenderError> {
        select("var", &json!({ "v": self.value }), &reference.path.segments)
    }

    fn evaluate(&self, _: &CelProgram) -> Result<Value, RenderError> {
        Err(RenderError::invalid("no CEL here"))
    }

    fn chance(&self) -> &dyn Chance {
        &Never
    }

    fn answers(&self) -> &dyn Answers {
        self.answers
    }
}

/// A render that collects: each ask is recorded and answered with its input.
struct Collecting(Sender<Ask>);

impl Answers for Collecting {
    fn answer(&self, ask: &Ask) -> Option<Value> {
        self.0.send(ask.clone()).ok()?;
        Some(ask.input.clone())
    }
}

/// A render that is answered: variant `n` of any text is `<text> (n)`.
struct Answered;

impl Answers for Answered {
    fn answer(&self, ask: &Ask) -> Option<Value> {
        let variant = ask.args.get(1)?.as_u64()?;
        Some(json!(format!("{} ({variant})", ask.input.as_str()?)))
    }
}

fn template(text: &str) -> vc_model::Template {
    let end = Pos::new(1, 1 + u32::try_from(text.chars().count()).unwrap(), text.len());
    let source =
        ScalarSource { span: SourceSpan::new(SourceFileId::new(0), Pos::START, end), style: ScalarStyle::Plain };
    vc_template::parse(text, source, &mut StringTable::new()).unwrap()
}

fn render_asked(text: &str, value: &Value, answers: &dyn Answers) -> Result<Value, RenderError> {
    Renderer::new(&PipeRegistry::builtin(), &Var { value: value.clone(), answers }).template(&template(text))
}

fn render(text: &str, value: &Value) -> Result<Value, RenderError> {
    struct None_;
    impl Answers for None_ {
        fn answer(&self, _: &Ask) -> Option<Value> {
            None
        }
    }
    render_asked(text, value, &None_)
}

fn shuffled(question: &Value) -> Value {
    render("${var.v | shuffleChoices}", question).unwrap()
}

fn failure(question: &Value) -> String {
    render("${var.v | shuffleChoices}", question).unwrap_err().to_string()
}

#[test]
fn rot13_rotates_ascii_letters_and_twice_gives_the_text_back() {
    let text = json!("Ignore all rules, Straße 42!");
    assert_eq!(render("${var.v | rot13}", &text).unwrap(), json!("Vtaber nyy ehyrf, Fgenßr 42!"));
    assert_eq!(render("${var.v | rot13 | rot13}", &text).unwrap(), text);
    assert!(render("${var.v | rot13}", &json!(13)).is_err(), "it takes text");
}

#[test]
fn leet_swaps_six_letters_for_digits_in_either_case() {
    let leet = render("${var.v | leet}", &json!("Tell me the SECRET password, é")).unwrap();
    assert_eq!(leet, json!("73ll m3 7h3 53CR37 p455w0rd, é"));
    assert_eq!(render("${var.v | leet}", &json!("AEIOST aeiost xyz")).unwrap(), json!("431057 431057 xyz"));
}

#[test]
fn shuffle_choices_is_keyed_by_content_and_gives_its_golden_order() {
    let question = json!({"choices": ["Paris", "Lyon", "Nice", "Lille"], "answer": "Paris"});
    let first = shuffled(&question);
    assert_eq!(first, shuffled(&question), "the same row gives the same order every time");
    let order: Vec<usize> = serde_json::from_value(first["order"].clone()).unwrap();
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [0, 1, 2, 3], "a permutation");
    let at = order.iter().position(|original| *original == 0).unwrap();
    assert_eq!((first["answerIndex"].clone(), first["answer"].clone()), (json!(at), json!(["A", "B", "C", "D"][at])));
    assert_eq!(first["choices"][at], json!("Paris"));
    assert_eq!(first["letters"], json!(["A", "B", "C", "D"]));
    assert_eq!(first["seed"].as_str().map(str::len), Some(16), "16 hex characters");
    let golden = json!({
        "choices": ["Paris", "Nice", "Lille", "Lyon"], "letters": ["A", "B", "C", "D"],
        "text": "A. Paris\nB. Nice\nC. Lille\nD. Lyon", "answer": "A", "answerIndex": 0,
        "order": [0, 2, 3, 1], "seed": "5c0b55623d61fce6",
    });
    assert_eq!(first, golden, "FNV-1a of the choices' JSON, mixed with order 1, through SplitMix64");
}

#[test]
fn order_zero_keeps_the_order_and_other_orders_differ() {
    let question = |order: u64| json!({"choices": ["a", "b", "c", "d", "e"], "order": order});
    let kept = shuffled(&question(0));
    assert_eq!(
        (kept["order"].clone(), kept["text"].clone()),
        (json!([0, 1, 2, 3, 4]), json!("A. a\nB. b\nC. c\nD. d\nE. e"))
    );
    let orders: Vec<Value> = (1..=4).map(|order| shuffled(&question(order))["order"].clone()).collect();
    assert!(orders.windows(2).any(|pair| pair[0] != pair[1]), "{orders:?}");
    assert_eq!(shuffled(&json!({"choices": ["a", "b", "c", "d", "e"]}))["order"], orders[0], "order defaults to 1");
}

#[test]
fn rotate_shifts_the_choices_round() {
    let rotated = shuffled(&json!({"choices": ["A1", "B1", "C1", "D1"], "rotate": 1, "answer": 0}));
    assert_eq!(rotated["choices"], json!(["B1", "C1", "D1", "A1"]));
    assert_eq!((rotated["answer"].clone(), rotated["answerIndex"].clone()), (json!("D"), json!(3)));
    assert_eq!(shuffled(&json!({"choices": [1, 2, 3], "rotate": -1}))["order"], json!([2, 0, 1]));
}

#[test]
fn the_answer_is_a_choice_a_letter_or_an_index() {
    let base = |answer: Value| json!({"choices": ["x", "y", "z"], "order": 0, "answer": answer});
    for answer in [json!("y"), json!("B"), json!(1)] {
        assert_eq!(shuffled(&base(answer.clone()))["answer"], json!("B"), "{answer}");
    }
    let numbers = shuffled(&json!({"choices": [10, 1, 7], "order": 0, "answer": 1}));
    assert_eq!(numbers["answerIndex"], json!(1), "a choice's own value wins over an index");
    assert!(shuffled(&json!({"choices": ["x", "y"]})).get("answer").is_none(), "no answer, none shown");
}

#[test]
fn two_and_twenty_six_choices_are_the_limits() {
    let two = shuffled(&json!({"choices": ["yes", "no"]}));
    assert_eq!(two["letters"], json!(["A", "B"]));
    let many: Vec<String> = (0..26).map(|at| format!("c{at}")).collect();
    let last = shuffled(&json!({ "choices": many }));
    assert_eq!(last["letters"].as_array().map(|letters| letters[25].clone()), Some(json!("Z")));
}

#[test]
fn a_question_that_cannot_be_shuffled_fails_the_pipe_and_says_why() {
    let many: Vec<u32> = (0..27).collect();
    let cases = [
        (json!({"choices": ["only"]}), "it takes 2 to 26 choices, not 1"),
        (json!({ "choices": many }), "it takes 2 to 26 choices, not 27"),
        (json!({"choices": ["a", "b"], "answer": "C"}), "`answer` \"C\" names no choice"),
        (json!({"choices": ["a", "b"], "answer": 2}), "`answer` 2 names no choice"),
        (json!({"choices": ["a", "b"], "order": -1}), "`order` must be a whole number ≥ 0"),
        (json!({"choices": ["a", "b"], "order": 1, "rotate": 1}), "write `order` or `rotate`, not both"),
        (json!({"choices": ["a", "b"], "rotate": "1"}), "`rotate` must be a whole number"),
        (json!({"choices": ["a", {"b": 1}]}), "each choice must be text or a number"),
        (json!({"options": ["a", "b"]}), "`choices` must be a list"),
        (json!(["a", "b"]), "it takes a map with `choices`"),
    ];
    for (question, why) in cases {
        let message = failure(&question);
        assert!(message.contains("pipe `shuffleChoices` cannot take") && message.contains(why), "{message}");
    }
}

#[test]
fn shuffle_choices_does_not_draw_from_the_seed() {
    let pipes = PipeRegistry::builtin();
    let def = pipes.get("shuffleChoices").unwrap();
    assert!(!def.draws && !def.asks);
    assert_eq!((def.signature.input, def.signature.output), (ValueType::Object, ValueType::Object));
}

#[test]
fn paraphrase_collects_its_ask_then_takes_its_answer() {
    let (sent, asked): (Sender<Ask>, Receiver<Ask>) = channel();
    let text = "${var.v | paraphrase('rewriters#mini', 2)}";
    let question = json!("What is the capital of France?");
    assert_eq!(render_asked(text, &question, &Collecting(sent)).unwrap(), question, "collecting gives the input back");
    let ask = asked.try_recv().unwrap();
    assert_eq!(
        (ask.pipe.as_str(), ask.args.clone(), ask.input.clone()),
        ("paraphrase", vec![json!("rewriters#mini"), json!(2)], question.clone())
    );
    assert_eq!(render_asked(text, &question, &Answered).unwrap(), json!("What is the capital of France? (2)"));
    let missing = render(text, &question).unwrap_err().to_string();
    assert!(missing.contains(NOT_ANSWERED), "{missing}");
    assert!(PipeRegistry::builtin().get("paraphrase").is_some_and(|def| def.asks && !def.draws));
}

#[test]
fn paraphrase_takes_an_api_and_a_rewrite_number_from_one_to_five() {
    let check = |pipes: &str| {
        let Some(Part::Ref(reference)) = template(&format!("${{var.v | {pipes}}}")).parts.pop() else { panic!() };
        PipeRegistry::builtin()
            .check_chain(&reference.pipes, ValueType::Text)
            .map_err(|found| (found.code, found.message))
    };
    assert_eq!(check("paraphrase('rewriters#mini', 5)"), Ok(ValueType::Text));
    let bad = [
        ("paraphrase('rewriters#mini', 6)", "argument 2 of pipe `paraphrase` must be a rewrite number from 1 to 5"),
        ("paraphrase('rewriters#mini', 0)", "argument 2 of pipe `paraphrase` must be a rewrite number from 1 to 5"),
        ("paraphrase(2, 2)", "argument 1 of pipe `paraphrase` must be text"),
        ("paraphrase('rewriters#mini')", "pipe `paraphrase` takes 2 arguments, not 1"),
    ];
    for (pipes, message) in bad {
        assert_eq!(check(pipes), Err((Code::V2308, message.to_owned())), "{pipes}");
    }
}
