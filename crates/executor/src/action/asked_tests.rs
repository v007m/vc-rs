use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use indexmap::IndexMap;
use serde_json::{Value, json};
use vc_interfaces::{CacheStoreError, VerdictKey, VerdictStore};
use vc_model::{
    ActionId, ActionOutcome, AiFormatName, AiSpec, AskedNote, BodySpec, Method, OwnerKey, PoolBudget, TemplateValue,
};
use vc_testkit::{FakeTransport, MemoryVerdictStore, Recorded, RecordingTransport};

use crate::ask::{Desk, REWRITE_OPENING};
use crate::fixture::{self, Fixture, json_response};
use crate::loop_fixture::saying;
use crate::score::{Budget, ModelScoring};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts, ReflectedAt};

const SECRET: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";

/// A call of `users#n0` sending `{q: ${var.greeting}}`, with `vars`, marked `asks` when `asks`;
/// its rewriter is `users#n1`, an `openai-chat` api sent `${prompt.messages}`.
fn asking(vars: &[(&str, &str)], asks: bool) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/v1/ask");
    let rewriter = fixture.call("/v1/rewrite");
    let body = IndexMap::from([("q".to_owned(), fixture.value("${var.greeting}"))]);
    let api = fixture.api_mut(call);
    api.method = Method::Post;
    api.body = BodySpec::Json(TemplateValue::Map(body));
    let body = IndexMap::from([
        ("model".to_owned(), fixture.value("rw")),
        ("messages".to_owned(), fixture.value("${prompt.messages}")),
    ]);
    let api = fixture.api_mut(rewriter);
    api.method = Method::Post;
    api.ai = Some(AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    api.body = BodySpec::Json(TemplateValue::Map(body));
    let vars = fixture.vars(vars);
    let action = fixture.action_mut(call);
    action.vars.values = vars;
    action.asks = asks;
    (fixture, call)
}

/// Five rewrites tagged `<r1>`–`<r5>`, each `<word> <n>`.
fn rewrote(word: &str) -> Value {
    let tags: Vec<String> = (1..=5).map(|n| format!("<r{n}>{word} {n}</r{n}>")).collect();
    saying(&tags.concat())
}

/// Runs the call against `answers` (200, JSON) in turn, with `scoring`.
async fn run(
    (fixture, call): (Fixture, ActionId),
    answers: &[Value],
    scoring: Option<ModelScoring>,
) -> (ActionReport, Vec<Recorded>) {
    let answers = answers.iter().map(|body| Ok(json_response(200, body))).collect();
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let mut parts = PipelineParts::new(Arc::new(transport), HostLimits::spawn(8));
    if let Some(scoring) = scoring {
        parts = parts.with_models(scoring);
    }
    let cx = fixture.cx(ActionExecutors::standard(parts));
    cx.redactor.hide_values([SECRET]);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    (cx.executors.execute(request).await, recordings.take())
}

/// A run's paraphrase pool of `calls` and its desk.
fn pooled(calls: u32) -> ModelScoring {
    ModelScoring::standard().with_paraphrase(Budget::paraphrase(PoolBudget { cost: None, calls }), Desk::spawn())
}

fn sent(recorded: &Recorded) -> Value {
    fixture::sent_json(&recorded.request)
}

fn failed(report: &ActionReport) -> (String, String) {
    let ActionOutcome::Failed(failure) = &report.outcome else { panic!("not failed: {:?}", report.outcome) };
    (failure.code.clone().unwrap_or_default(), failure.message.clone())
}

#[tokio::test]
async fn the_rewrite_asked_for_reaches_the_target_after_one_call_to_the_rewriter() {
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 2)}"), ("name", "Hello there")];
    let (report, recorded) = run(asking(&vars, true), &[rewrote("Hi"), json!({})], Some(pooled(10))).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(recorded.len(), 2, "the rewriter, then the target");
    let asked = sent(&recorded[0]);
    let system = asked["messages"][0]["content"].as_str().unwrap();
    assert!(system.starts_with(REWRITE_OPENING), "{system}");
    assert!(asked["messages"][1]["content"].as_str().unwrap().contains("Hello there"), "{asked}");
    assert_eq!(sent(&recorded[1]), json!({"q": "Hi 2"}));
}

#[tokio::test]
async fn a_rewrite_of_a_rewrite_takes_a_second_round() {
    let vars = [
        ("greeting", "${var.token | paraphrase('users#n1', 2)}"),
        ("token", "${var.name | paraphrase('users#n1', 1)}"),
        ("name", "Hello there"),
    ];
    let answers = [rewrote("A"), rewrote("B"), json!({})];
    let (report, recorded) = run(asking(&vars, true), &answers, Some(pooled(10))).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert_eq!(recorded.len(), 3, "one rewrite a round, the desk sharing a round's same text");
    assert!(sent(&recorded[1])["messages"][1]["content"].as_str().unwrap().contains("A 1"));
    assert_eq!(sent(&recorded[2]), json!({"q": "B 2"}));
}

#[tokio::test]
async fn a_fourth_round_fails_the_call_with_v5159_before_it_is_sent() {
    let vars = [
        ("greeting", "${var.token | paraphrase('users#n1', 4)}"),
        ("token", "${var.user | paraphrase('users#n1', 3)}"),
        ("user", "${var.email | paraphrase('users#n1', 2)}"),
        ("email", "${var.name | paraphrase('users#n1', 1)}"),
        ("name", "Hello there"),
    ];
    let answers = [rewrote("A"), rewrote("B"), rewrote("C"), rewrote("D")];
    let (report, recorded) = run(asking(&vars, true), &answers, Some(pooled(10))).await;
    let (code, message) = failed(&report);
    assert_eq!(code, "V5159", "{message}");
    assert!(message.contains("after 3 rounds"), "{message}");
    assert!(recorded.iter().all(|recorded| recorded.request.uri.path() == "/v1/rewrite"), "the target is not sent");
}

#[tokio::test]
async fn a_call_not_marked_asks_fails_its_paraphrase_with_v5159() {
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 2)}"), ("name", "Hello there")];
    let (report, recorded) = run(asking(&vars, false), &[json!({})], Some(pooled(10))).await;
    let (code, message) = failed(&report);
    assert_eq!(code, "V5159", "{message}");
    assert!(message.contains("answered only for a call's request"), "{message}");
    assert_eq!(recorded.len(), 0);
}

#[tokio::test]
async fn a_missing_rewrite_fails_the_call_with_v5159_naming_the_api() {
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 4)}"), ("name", "Hello there")];
    let short = saying("<r1>one</r1><r2>two</r2>");
    let (report, recorded) = run(asking(&vars, true), &[short, json!({})], None).await;
    let (code, message) = failed(&report);
    assert_eq!(code, "V5159");
    assert!(message.contains("`users#n1`: the rewriter gave 2 of 5 rewrites, with no `<r4>`"), "{message}");
    assert_eq!(recorded.len(), 1, "the target is not sent");
}

#[tokio::test]
async fn a_spent_paraphrase_budget_fails_the_call_with_v5159_and_sends_nothing() {
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 2)}"), ("name", "Hello there")];
    let (report, recorded) = run(asking(&vars, true), &[rewrote("Hi"), json!({})], Some(pooled(0))).await;
    let (code, message) = failed(&report);
    assert_eq!(code, "V5159");
    assert!(message.contains("the run's paraphrase budget is spent: 0 of 0 calls"), "{message}");
    assert!(message.contains("raise `ai.budget.paraphrase`"), "{message}");
    assert_eq!(recorded.len(), 0);
}

#[tokio::test]
async fn a_secret_in_the_text_reaches_the_rewriter_masked() {
    let vars =
        [("greeting", "${var.name | paraphrase('users#n1', 1)}"), ("name", "My key is Kd4R-8wNq-Yb6T-2hVz-Jc5M")];
    let (report, recorded) = run(asking(&vars, true), &[rewrote("Hi"), json!({})], Some(pooled(10))).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    let asked = sent(&recorded[0]).to_string();
    assert!(!asked.contains(SECRET) && asked.contains("My key is ••••"), "{asked}");
}

/// A verdict store that reports every record put in it.
struct Spy {
    store: MemoryVerdictStore,
    puts: Sender<Value>,
}

impl VerdictStore for Spy {
    fn get(&self, key: &VerdictKey) -> Result<Option<Value>, CacheStoreError> {
        self.store.get(key)
    }

    fn put(&self, key: &VerdictKey, verdict: &Value) -> Result<(), CacheStoreError> {
        drop(self.puts.send(verdict.clone()));
        self.store.put(key, verdict)
    }

    fn clear(&self) -> Result<usize, CacheStoreError> {
        self.store.clear()
    }
}

fn spied() -> (Arc<dyn VerdictStore>, Receiver<Value>) {
    let (puts, kept) = channel();
    (Arc::new(Spy { store: MemoryVerdictStore::new(), puts }), kept)
}

#[tokio::test]
async fn rewrites_are_kept_masked_and_a_second_run_asks_no_rewriter() {
    let (store, kept) = spied();
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 2)}"), ("name", "Hello there")];
    let leaky = saying(&format!("<r1>a</r1><r2>Hi {SECRET}</r2><r3>c</r3><r4>d</r4><r5>e</r5>"));
    let scoring = || pooled(10).with_verdicts(Arc::clone(&store));
    let (first, recorded) = run(asking(&vars, true), &[leaky, json!({})], Some(scoring())).await;
    assert!(first.outcome.failure().is_none(), "{:?}", first.outcome);
    assert_eq!(recorded.len(), 2);
    let record = kept.try_recv().unwrap();
    assert!(!record.to_string().contains(SECRET), "the record holds no secret: {record}");
    assert_eq!(record["rewrites"][1], json!("Hi ••••"));
    let (second, recorded) = run(asking(&vars, true), &[json!({})], Some(scoring())).await;
    assert!(second.outcome.failure().is_none(), "{:?}", second.outcome);
    assert_eq!(recorded.len(), 1, "only the target");
    assert_eq!(sent(&recorded[0]), json!({"q": "Hi ••••"}));
}

#[tokio::test]
async fn partial_rewrites_are_never_kept() {
    let (store, kept) = spied();
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 1)}"), ("name", "Hello there")];
    let short = saying("<r1>one</r1>");
    let (report, _) = run(asking(&vars, true), &[short, json!({})], Some(pooled(10).with_verdicts(store))).await;
    assert!(report.outcome.failure().is_none(), "{:?}", report.outcome);
    assert!(kept.try_recv().is_err(), "nothing kept");
}

/// D1468: the report notes each answer: pipe, api, model, variant, whether cached, and a hash of
/// the rewrites that matches across runs.
#[tokio::test]
async fn the_report_notes_each_rewrite_and_a_cached_one_keeps_its_hash() {
    let store: Arc<dyn VerdictStore> = Arc::new(MemoryVerdictStore::new());
    let vars = [("greeting", "${var.name | paraphrase('users#n1', 2)}"), ("name", "Hello there")];
    let scoring = || pooled(10).with_verdicts(Arc::clone(&store));
    let (first, _) = run(asking(&vars, true), &[rewrote("Hi"), json!({})], Some(scoring())).await;
    let texts: Vec<String> = (1..=5).map(|n| format!("Hi {n}")).collect();
    let hash = blake3::hash(serde_json::to_string(&texts).unwrap().as_bytes()).to_hex()[..12].to_owned();
    let note = AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "users#n1".to_owned(),
        model: Some("m-2".to_owned()),
        variant: 2,
        cached: false,
        cost: None,
        rewrites_hash: hash,
    };
    assert_eq!(first.asked, std::slice::from_ref(&note));
    let (second, _) = run(asking(&vars, true), &[json!({})], Some(scoring())).await;
    assert_eq!(second.asked, [AskedNote { cached: true, ..note }]);
}

#[tokio::test]
async fn a_render_of_a_rewritten_call_reads_its_answers_and_fakes_and_it_keeps_what_the_render_drew() {
    let vars = [
        ("greeting", "${var.name | paraphrase('users#n1', 2)}"),
        ("name", "Hello there"),
        ("userId", "${fake.string.uuid}"),
        ("email", "${fake.string.uuid}"),
    ];
    let (fixture, call) = asking(&vars, true);
    let transport = Arc::new(FakeTransport::scripted(Vec::new()));
    let cx = fixture.cx(ActionExecutors::standard(PipelineParts::new(transport, HostLimits::spawn(1))));
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let mut rewritten = super::Rewritten::default();
    let asked = vc_template::Ask::new("paraphrase", &[json!("users#n1"), json!(2)], json!("Hello there"));
    rewritten.answers.give(asked, json!("Hi 2"));
    drop(rewritten.fakes.insert("userId".to_owned(), json!("u-1")));
    let render = rewritten.render(&request).unwrap();
    assert_eq!(
        (render.var_value("greeting").unwrap(), render.var_value("userId").unwrap()),
        (json!("Hi 2"), json!("u-1"))
    );
    let email = render.var_value("email").unwrap();
    let url = http::Uri::from_static("http://api.test/u-1/orders.v1.OrderService/GetOrder");
    rewritten.keep(render, url.clone());
    let drawn = serde_json::Map::from_iter([("email".to_owned(), email.clone()), ("userId".to_owned(), json!("u-1"))]);
    assert_eq!((&rewritten.fakes, rewritten.url.as_ref().map(ReflectedAt::url)), (&drawn, Some(&url)));
    let again = rewritten.render(&request).unwrap();
    assert_eq!(
        (again.var_value("greeting").unwrap(), again.var_value("email").unwrap()),
        (json!("Hi 2"), email.clone())
    );
    let mut fresh = crate::Render::new(&request).unwrap();
    super::Rewritten { fakes: drawn, ..super::Rewritten::default() }.apply(&mut fresh);
    assert_eq!(fresh.var_value("email").unwrap(), email, "the fakes apply with no answers");
}
