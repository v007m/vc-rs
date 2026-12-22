use vc_interfaces::{Row, TestRow};
use vc_model::{Event, Names, SummaryStatus, TestStatus};

use crate::conversation_view::ConversationView;
use crate::summary_testing;
use crate::testing::{self, Capture};
use crate::view::OwnerView;

/// The scripted run with one exchange before every finished action.
fn with_exchanges(events: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::new();
    for event in events {
        if let Event::ActionFinished { action, owner, .. } = &event {
            let exchange = Box::new(testing::exchange("{\"email\":\"x\"}", "{\"id\":1}"));
            out.push(Event::Exchanged { action: *action, owner: *owner, exchange, asked: Vec::new() });
        }
        out.push(event);
    }
    out
}

fn recorded() -> (Vec<Row>, crate::RunSnapshot) {
    let (capture, _captured) = Capture::new();
    let context = testing::context(capture);
    let events = with_exchanges(testing::script(&context.program(), context.plan()));
    testing::record(&context, &events)
}

/// A test row's ID, example row and repeat.
type Position<'a> = (&'a str, Option<u32>, u32);

fn tests(rows: &[Row]) -> Vec<&TestRow> {
    rows.iter().filter_map(|row| if let Row::Test(test) = row { Some(test) } else { None }).collect()
}

#[test]
fn gives_a_row_per_finished_test_with_its_checks() {
    let (rows, _) = recorded();
    let tests = tests(&rows);
    let ids: Vec<Position<'_>> = tests.iter().map(|t| (t.test_id.as_str(), t.example_row, t.repeat_index)).collect();
    assert_eq!(ids[1..3], [("users.crud#rejectsBadEmail", Some(0), 0), ("users.crud#rejectsBadEmail", Some(1), 0)]);
    assert_eq!(ids[4], ("users.crud#listsUsers", None, 1));
    let statuses: Vec<_> = tests.iter().map(|t| t.status).collect();
    assert_eq!(statuses[2], Some(TestStatus::Blocked));
    assert_eq!(tests[2].blocked_by.as_deref(), Some("seed"));
    assert_eq!(tests[1].message.as_deref(), Some("expected 400, got 201"));
    assert_eq!(tests[5].message.as_deref(), Some("rewrite pending"));
}

#[test]
fn keeps_each_check_with_its_source() {
    let (rows, _) = recorded();
    let tests = tests(&rows);
    let check = &tests[1].checks[1];
    assert_eq!(
        (check.kind.as_str(), check.path.as_deref(), check.passed),
        ("body.match", Some("errors[0].field"), false)
    );
    assert_eq!((check.expected.as_str(), check.file.as_str()), ("\"email\"", "services/users/crud.test.yaml"));
    assert!(check.line > 0 && check.origin.starts_with("test "), "{check:?}");
    assert!(tests[0].duration_ms > 0.0);
}

#[test]
fn keeps_bodies_only_where_history_bodies_says() {
    let (rows, _) = recorded();
    let Row::Exchange(seed) = &rows[0] else { panic!("the lifecycle exchange comes first: {rows:?}") };
    assert_eq!((seed.action.as_str(), seed.api_id.as_deref()), ("seed", Some("users#create")));
    assert_eq!(seed.request_body, None, "a passed lifecycle action keeps no bodies by default");
    let tests = tests(&rows);
    assert_eq!(tests[0].exchanges.len(), 1);
    assert_eq!(tests[0].exchanges[0].response_body, None, "a passed test keeps no bodies");
    assert_eq!(tests[1].exchanges[0].response_body.as_deref(), Some(&b"{\"id\":1}"[..]), "a failed one does");
    assert_eq!(tests[3].exchanges.len(), 2, "both attempts of the flaky test");
    assert_eq!((tests[2].exchanges.len(), tests[5].exchanges.len()), (0, 0), "never ran");
}

#[test]
fn snapshots_the_whole_run() {
    let (_, snapshot) = recorded();
    assert_eq!(snapshot.files, ["users.crud"]);
    assert_eq!(snapshot.tests.len(), 6);
    assert_eq!(snapshot.lifecycle.len(), 1);
    assert_eq!(snapshot.cleanups.len(), 1);
    let failed = &snapshot.tests[1];
    assert!(failed.detail.contains("errors[0].field"), "{}", failed.detail);
    assert_eq!(failed.exchanges[0].api.as_deref(), Some("users#create"));
    assert_eq!(snapshot.tests[0].detail, "");
    assert_eq!(snapshot.run().id, 7);
}

#[test]
fn keeps_the_config_s_project_for_the_reports() {
    let (capture, _captured) = Capture::new();
    let (program, plan) = testing::project();
    let mut named = (*program).clone();
    named.config.project = Some("shop".to_owned());
    let context = crate::ReporterContext::new(std::sync::Arc::new(named), plan, capture);
    let snapshot = crate::Recorder::new(&context).finish(crate::RunFacts::of(7, &testing::summary()), Vec::new());
    assert_eq!(snapshot.project(), "shop");
    assert_eq!(testing::snapshot().project(), "vibranium", "no `project`, the fallback");
}

#[test]
fn a_load_run_s_failed_exchange_is_named_and_cut_as_a_failed_test_s() {
    let config = "syntaxVersion: 2\nprofiles: [{id: dev, default: true}]\nvars: {baseUrl: 'http://x'}\n";
    let small = format!("{config}history: {{maxBodySize: 4b}}\n");
    for (config, kept) in [(config.to_owned(), &b"{\"id\":1}"[..]), (small, &b"{\"id"[..])] {
        let (program, plan) = testing::project_of(&[
            ("vibranium.config.yaml", &config),
            (
                "services/users/users.api.yaml",
                "baseUrl: ${var.baseUrl}\napis:\n  - id: create\n    method: POST\n    path: /users\n",
            ),
            (
                "services/users/crud.test.yaml",
                "beforeAll:\n  - id: seed\n    call: users#create\ntests:\n  - id: getsOne\n    call: users#create\n",
            ),
        ]);
        let seed = plan.files[0].before_all[0].action;
        let names = Names::new(program, &plan);
        let row = crate::failed_exchange(&names, Some(seed), &testing::exchange("{}", "{\"id\":1}"));
        assert_eq!((row.action.as_str(), row.api_id.as_deref(), row.status), ("seed", Some("users#create"), Some(201)));
        assert_eq!(row.response_body.as_deref(), Some(kept), "a failure keeps its bodies, cut at maxBodySize");
        assert_eq!(row.body_truncated, kept.len() == 4);
        let unnamed = crate::failed_exchange(&names, None, &testing::exchange("{}", ""));
        assert_eq!((unnamed.action.as_str(), unnamed.api_id), ("", None));
    }
}

#[test]
fn a_summary_is_a_row_of_its_own_beside_the_instances() {
    let (capture, _captured) = Capture::new();
    let context = testing::context(capture);
    let program = context.program();
    let statuses =
        [SummaryStatus::Failed, SummaryStatus::Passed, SummaryStatus::AllowedFailure, SummaryStatus::Partial];
    let events: Vec<Event> = statuses.into_iter().map(|status| summary_testing::finished(&program, status)).collect();
    let (rows, _) = testing::record(&context, &events);
    let tests = tests(&rows);
    let summary = tests[0];
    assert!(summary.summary, "it is marked a summary (D1322)");
    assert_eq!(
        (summary.test_id.as_str(), summary.label.as_deref()),
        ("users.crud#listsUsers", Some("users.crud#listsUsers › summary"))
    );
    assert_eq!((summary.example_row, summary.cell, summary.status), (None, None, Some(TestStatus::Failed)));
    assert!(summary.message.as_deref().is_some_and(|message| message.contains("V5150")), "{summary:?}");
    let statuses: Vec<Option<TestStatus>> = tests.iter().map(|test| test.status).collect();
    let expected = [TestStatus::Failed, TestStatus::Passed, TestStatus::AllowedFailure, TestStatus::Skipped].map(Some);
    assert_eq!(statuses, expected);
    assert!(tests[3].reason.is_some() && tests[3].message.is_none(), "a partial summary says why it was skipped");
}

#[test]
fn snapshots_each_conversation_with_its_texts_kept_as_its_bodies_are() {
    let (capture, _captured) = Capture::new();
    let context = testing::context(capture);
    let events = crate::conversation_testing::conversed(testing::script(&context.program(), context.plan()));
    let (_, snapshot) = testing::record(&context, &events);
    let conversations = &snapshot.conversations;
    assert_eq!(conversations.len(), 2, "{conversations:?}");
    let of = |wanted: u32| {
        let ran =
            |view: &&ConversationView| matches!(view.owner, OwnerView::Instance { instance } if instance == wanted);
        conversations.iter().find(ran).expect("the test's conversation")
    };
    let (passed, failed) = (of(0), of(1));
    assert_eq!((passed.transcript.opening.as_deref(), passed.transcript.turns[1].text.as_str()), (None, ""));
    assert_eq!(passed.transcript.turns[0].tools[0].name, "lookupOrder", "names stay");
    assert_eq!(failed.transcript.turns[1].text, "Your order 4411 is processing.", "a failed test keeps its texts");
    assert_eq!(failed.transcript.stopped, vc_model::Stopped::Max);
    let again = crate::RunSnapshot::from_json(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(again.conversations, snapshot.conversations, "it reads back");
}

/// D1521: a call's paraphrase notes are kept on its exchange in the snapshot, through a save and
/// a read, so the HTML report written from it shows them.
#[test]
fn snapshots_a_calls_paraphrase_notes_on_its_exchange() {
    let note = vc_model::AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: None,
        variant: 1,
        cached: true,
        cost: None,
        rewrites_hash: "0123456789ab".to_owned(),
    };
    let (capture, _captured) = Capture::new();
    let context = testing::context(capture);
    let mut events = with_exchanges(testing::script(&context.program(), context.plan()));
    for event in &mut events {
        if let Event::Exchanged { asked, .. } = event {
            asked.push(note.clone());
        }
    }
    let snapshot = testing::record(&context, &events).1;
    let exchanges: Vec<_> = snapshot.tests.iter().flat_map(|test| &test.exchanges).collect();
    assert_ne!(exchanges.len(), 0, "the run has test exchanges");
    assert!(exchanges.iter().all(|view| view.asked == std::slice::from_ref(&note)), "{exchanges:?}");
    let read: crate::RunSnapshot = serde_json::from_value(serde_json::to_value(&snapshot).unwrap()).unwrap();
    assert_eq!(read.tests, snapshot.tests, "the notes survive a save and a read");
}
