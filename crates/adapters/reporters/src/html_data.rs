//! The HTML report's data (D169): the keys `report.js` loads with `VIB.get` — `summary`, `index`,
//! `tests/<shard>` and `bodies/<hash>`, each body stored once under its BLAKE3 hash. The
//! `summary` key carries each test's summary as the console's grid (D1326). A test's looped calls
//! carry their transcripts, with the console's loop line (D1368).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use vc_model::Location;

use crate::conversation_view::ConversationView;
use crate::judges::JudgeTally;
use crate::score_view::ScoreView;
use crate::summary_view::SummaryView;
use crate::view::{CheckView, ExchangeView, RunSnapshot, TestView};
use crate::{encode, paraphrases, text};

/// Tests per `tests/<shard>` key: the detail pane loads one shard at a time.
pub const SHARD: usize = 500;

/// Hex digits of a body's BLAKE3 hash used as its key.
const HASH_LEN: usize = 32;

/// Every key of the report's data, in the order they are written.
pub fn entries(snapshot: &RunSnapshot) -> Vec<(String, Value)> {
    let files = files(snapshot);
    let mut bodies = BTreeMap::new();
    let mut entries =
        vec![("summary".to_owned(), summary(snapshot, &files)), ("index".to_owned(), index(snapshot, &files))];
    for (number, shard) in snapshot.tests.chunks(SHARD).enumerate() {
        let tests: Map<String, Value> = shard
            .iter()
            .enumerate()
            .map(|(at, view)| {
                let looped = ConversationView::of_instance(&snapshot.conversations, view.instance);
                ((number * SHARD + at).to_string(), test(view, &looped, &mut bodies))
            })
            .collect();
        entries.push((format!("tests/{number}"), Value::Object(tests)));
    }
    entries.extend(bodies.into_iter().map(|(hash, body)| (format!("bodies/{hash}"), Value::String(body))));
    entries
}

/// The files in the order they started, then any file only a test names.
fn files(snapshot: &RunSnapshot) -> Vec<String> {
    let mut files = snapshot.files.clone();
    for view in &snapshot.tests {
        if !files.contains(&view.file) {
            files.push(view.file.clone());
        }
    }
    files
}

/// The run, its totals, lifecycle and failed teardown blocks (D304), its files, and its model
/// score totals (`judges`, null when it had no model score; D1294), its rollup by tag
/// (`byTag`, D1452) and its known tags (`knownTags`, D1520); a profile
/// or file with a `name` is shown with it: `dev "Local dev"`, `users.crud — Users CRUD`.
fn summary(snapshot: &RunSnapshot, files: &[String]) -> Value {
    let run = &snapshot.run;
    let titled =
        |id: &String| snapshot.profile_names.get(id).map_or_else(|| id.clone(), |name| format!("{id} \"{name}\""));
    let profiles = run.profiles.iter().map(titled);
    let files: Vec<String> = files.iter().map(|file| file_title(snapshot, file)).collect();
    json!({
        "run": {
            "id": run.id,
            "status": encode::run_status(run.status),
            "startedMs": run.started_ms,
            "durationMs": run.duration_ms,
            "profiles": profiles.collect::<Vec<_>>(),
            "seed": run.seed,
        },
        "totals": encode::totals(run.totals),
        "lifecycle": lifecycle(snapshot),
        "teardownFailures": snapshot.teardown_failures,
        "setupFailures": snapshot.setup_failures,
        "files": files,
        "shardSize": SHARD,
        "judges": JudgeTally::of_snapshot(snapshot).to_json(),
        "summaries": snapshot.summaries.iter().map(summary_grid).collect::<Vec<_>>(),
        "byTag": snapshot.by_tag(),
        "knownTags": known_tags(snapshot),
    })
}

/// Each known tag of the run's tests, once and sorted, with its registry title and link (D1520):
/// `{tag, title, link}`, the title null for a pattern namespace's tag.
fn known_tags(snapshot: &RunSnapshot) -> Vec<Value> {
    let tags: BTreeSet<&String> = snapshot.tests.iter().flat_map(|view| &view.tags).collect();
    let known = |tag: &String| {
        let link = vc_model::tag_link(tag)?;
        Some(json!({"tag": tag, "title": vc_model::tag_title(tag), "link": link}))
    };
    tags.into_iter().filter_map(known).collect()
}

/// A summarised test's summary (D1326) as the console's grid: `{label, test, status, head,
/// columns, rows: [{label, measure, values}], message}`.
fn summary_grid(view: &SummaryView) -> Value {
    let grid = vc_model::summary_grid(&view.cells, view.status, (view.ran, view.planned, view.scope));
    let rows = grid.rows.iter().map(|row| json!({"label": row.label, "measure": row.measure, "values": row.values}));
    json!({
        "label": view.label,
        "test": view.test,
        "status": view.status.key(),
        "head": grid.head,
        "columns": grid.columns,
        "rows": rows.collect::<Vec<_>>(),
        "message": view.message(),
    })
}

/// A file's ID, followed by its `name` when it gives one.
fn file_title(snapshot: &RunSnapshot, file: &str) -> String {
    let name = snapshot.tests.iter().find(|view| view.file == file).and_then(|view| view.file_name.as_deref());
    name.map_or_else(|| file.to_owned(), |name| format!("{file} — {name}"))
}

/// Lifecycle actions, cleanups and abandoned cleanups as one list of lines.
fn lifecycle(snapshot: &RunSnapshot) -> Vec<Value> {
    let line = |label: String, status: &str, message: Option<&String>| json!({"label": label, "status": status, "message": message});
    let steps = snapshot
        .lifecycle
        .iter()
        .map(|step| line(step.action.clone(), &step.status, step.failure.as_ref().map(|failed| &failed.message)));
    let cleanups = snapshot.cleanups.iter().map(|cleanup| {
        let message = cleanup.failure.as_ref().map(|failed| &failed.message);
        line(format!("cleanup {}", cleanup.action), &cleanup.status, message)
    });
    let abandoned = snapshot.abandoned.iter().map(|gone| line(format!("cleanup {}", gone.action), "abandoned", None));
    steps.chain(cleanups).chain(abandoned).collect()
}

/// One row per test: `[label, name, file, status, ms, tags]`; the label is unique per instance,
/// and the name, shown in its place, is the label followed by the test's `name`.
fn index(snapshot: &RunSnapshot, files: &[String]) -> Value {
    let rows = snapshot.tests.iter().map(|view| {
        let file = files.iter().position(|file| *file == view.file);
        let name = view.name.as_ref().map(|_| view.titled());
        json!([view.label, name, file, text::status(view.status), view.duration_ms(), view.tags])
    });
    Value::Array(rows.collect())
}

fn test(view: &TestView, looped: &[&ConversationView], bodies: &mut BTreeMap<String, String>) -> Value {
    let checks: Vec<Value> = view.checks().map(check).collect();
    let conversations: Vec<Value> = looped.iter().map(|found| conversation(found)).collect();
    let exchanges: Vec<Value> = view.exchanges.iter().map(|exchange| self::exchange(exchange, bodies)).collect();
    json!({
        "location": view.location.as_ref().map(place),
        "blockedBy": view.blocked_by,
        "reason": view.reason,
        "message": if view.detail.is_empty() { view.message.clone() } else { Some(view.detail.clone()) },
        "checks": checks,
        "exchanges": exchanges,
        "conversations": conversations,
    })
}

/// A looped call (D1368): its action, the console's loop line, and its transcript.
fn conversation(found: &ConversationView) -> Value {
    json!({"action": found.action, "headline": found.transcript.headline(), "transcript": found.transcript})
}

fn check(check: &CheckView) -> Value {
    let mut data = json!({
        "label": check.key,
        "passed": check.passed,
        "expected": text::value(&check.expected),
        "actual": check.actual.as_ref().map(text::value),
        "location": check.location.as_ref().map(place),
    });
    if let (Some(score), Some(fields)) = (&check.score, data.as_object_mut()) {
        fields.insert("score".to_owned(), self::score(score));
    }
    data
}

/// A `scores` check's score (D1208): its numbers and words, and its detail as JSON text.
fn score(score: &ScoreView) -> Value {
    json!({
        "scorer": score.scorer,
        "value": score.value,
        "verdict": score.verdict,
        "threshold": score.threshold,
        "gates": score.gates,
        "reason": score.reason,
        "raw": (!score.raw.is_null()).then(|| text::value(&score.raw)),
    })
}

fn exchange(exchange: &ExchangeView, bodies: &mut BTreeMap<String, String>) -> Value {
    let messages = (!exchange.messages.is_empty()).then(|| Value::from(exchange.messages.clone()).to_string());
    let mut keep = |body: &Option<String>| body.as_ref().map(|text| stored(text, bodies));
    let mut data = json!({
        "action": exchange.action,
        "method": exchange.method,
        "url": exchange.url,
        "status": exchange.status,
        "ms": exchange.timing.total,
        "requestHeaders": exchange.request_headers,
        "requestBody": keep(&exchange.request_body),
        "responseHeaders": exchange.response_headers,
        "responseBody": keep(&exchange.response_body),
        "truncated": exchange.truncated,
    });
    if let Some(messages) = keep(&messages) {
        data["messages"] = Value::String(messages);
    }
    if !exchange.asked.is_empty() {
        data["asked"] = paraphrases::asked_json(&exchange.asked);
    }
    data
}

/// Stores `body` once and returns its key.
fn stored(body: &str, bodies: &mut BTreeMap<String, String>) -> String {
    let hex = blake3::hash(body.as_bytes()).to_hex();
    let hash = hex.as_str().get(..HASH_LEN).unwrap_or_default().to_owned();
    bodies.entry(hash.clone()).or_insert_with(|| body.to_owned());
    hash
}

fn place(at: &Location) -> String {
    format!("{}:{}", at.path, at.line)
}
