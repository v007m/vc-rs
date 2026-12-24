//! The Run tab: `a` asks for a watched run, the feed fills the tests by file, the chosen test
//! shows its checks, and `r`, `R` and `f` rerun and filter what ran.

mod support;

use crossterm::event::KeyCode;
use insta::assert_snapshot;
use support::{Outcome, carry, engine, feed_of, press, run_of, screen, tui};
use vc_engine::{Event, OwnerKey, RunFeed, SelectRequest, Sequenced, TestStatus};
use vc_tui::{Ask, Flight, Tui, Update};

const SIZE: (u16, u16) = (100, 24);

#[test]
fn a_runs_every_test_under_the_profiles_and_only_one_run_at_a_time() {
    let mut tui = tui();
    let request = run_of(press(&mut tui, &[KeyCode::Char('a')])).unwrap();
    assert_eq!(request.plan.profiles, ["staging"]);
    assert_eq!((request.plan.select, request.failed, request.watch), (SelectRequest::default(), false, None));
    assert_eq!(press(&mut tui, &[KeyCode::Char('a')]), None, "a run is already starting");
    assert_eq!(press(&mut tui, &[KeyCode::Char('R')]), None);
    assert!(screen(&tui, SIZE).lines().nth(1).unwrap_or_default().starts_with("starting…"));
    assert_eq!(press(&mut tui, &[KeyCode::Char('x')]), Some(Ask::Stop(Flight::Run)));
}

#[test]
fn x_says_the_run_is_stopping_and_the_footer_says_a_second_x_skips_its_cleanups() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('a')]);
    assert!(!screen(&tui, SIZE).contains("again: skip cleanups"), "nothing is stopping yet");
    assert_eq!(press(&mut tui, &[KeyCode::Char('x')]), Some(Ask::Stop(Flight::Run)));
    let shown = screen(&tui, SIZE);
    assert!(shown.lines().nth(1).unwrap_or_default().starts_with("stopping…"), "{shown}");
    assert!(shown.lines().last().unwrap_or_default().contains("x  again: skip cleanups"), "{shown}");
    assert_eq!(press(&mut tui, &[KeyCode::Char('x')]), Some(Ask::Stop(Flight::Run)), "as the footer says");
}

#[tokio::test]
async fn a_run_refused_while_another_is_in_progress_leaves_the_last_ones_results_shown() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Down]);
    let before = screen(&tui, SIZE);
    assert!(matches!(press(&mut tui, &[KeyCode::Char('a')]), Some(Ask::Run(_))));
    tui.update(&Update::RunFailed("a run or load run is in progress: x on its tab stops it".to_owned()));
    let after = screen(&tui, SIZE);
    assert_eq!(
        after.lines().nth(1).unwrap_or_default(),
        "error a run or load run is in progress: x on its tab stops it"
    );
    assert!(after.lines().skip(2).eq(before.lines().skip(2)), "the results and the chosen test stay:\n{after}");
}

#[tokio::test]
async fn a_watched_run_lists_the_tests_by_file_and_the_chosen_ones_checks() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    assert_snapshot!("run_done", screen(&tui, SIZE));
    press(&mut tui, &[KeyCode::Down, KeyCode::Down]);
    assert_snapshot!("run_failed_test", screen(&tui, SIZE));
    assert_eq!(press(&mut tui, &[KeyCode::Char('x')]), None, "nothing to stop");
    let rerun = run_of(press(&mut tui, &[KeyCode::Char('r')])).unwrap();
    assert_eq!((rerun.plan.select.ids, rerun.failed), (vec!["users.crud#createsUser".to_owned()], false));
}

#[tokio::test]
async fn f_lists_only_the_failures_and_big_r_reruns_them() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Char('f'), KeyCode::Down]);
    let shown = screen(&tui, SIZE);
    assert!(shown.contains("Tests · 2 files · failures only") && shown.contains("✕ createsUser"), "{shown}");
    assert!(!shown.contains("listsUsers") && !shown.contains("orders.flow"), "{shown}");
    let rerun = run_of(press(&mut tui, &[KeyCode::Char('R')])).unwrap();
    assert_eq!((rerun.plan.select, rerun.failed), (SelectRequest::default(), true));
}

#[test]
fn a_run_that_fails_shows_why_and_a_new_one_can_start() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('a')]);
    tui.update(&Update::RunFailed("unknown profile `prod`\n  help: the profiles are staging".to_owned()));
    let status = screen(&tui, SIZE).lines().nth(1).unwrap_or_default().to_owned();
    assert_eq!(status, "error unknown profile `prod`");
    assert!(matches!(press(&mut tui, &[KeyCode::Char('a')]), Some(Ask::Run(_))));
}

#[test]
fn missed_events_are_counted_and_control_characters_never_reach_the_terminal() {
    let mut tui = tui();
    press(&mut tui, &[KeyCode::Char('a')]);
    tui.update(&Update::Run(RunFeed::Missed { count: 3 }));
    tui.update(&Update::RunFailed("bad\u{1b}[2Jname".to_owned()));
    let status = screen(&tui, SIZE).lines().nth(1).unwrap_or_default().to_owned();
    assert_eq!(status, "error bad·[2Jname  missed 3 events; `vc history` has them");
}

#[tokio::test]
async fn the_request_count_is_every_request_sent_not_only_those_the_pane_keeps() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        let times =
            if matches!(&item, RunFeed::Event(Sequenced { event: Event::Exchanged { .. }, .. })) { 100 } else { 1 };
        for _ in 0..times {
            tui.update(&Update::Run(item.clone()));
        }
    }
    let status = screen(&tui, SIZE).lines().nth(1).unwrap_or_default().to_owned();
    assert!(status.contains("  300 requests"), "{status}");
}

#[tokio::test]
async fn a_retried_test_shows_the_checks_of_its_last_attempt_only() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for item in retried(feed_of(&engine().unwrap(), ask).await.unwrap()) {
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down]);
    let shown = screen(&tui, SIZE);
    assert_eq!(shown.matches("✕ status :8").count(), 1, "{shown}");
    assert!(shown.contains("  6 requests"), "{shown}");
}

/// The feed as it would be had each test instance run twice, as `retry` runs a failed one:
/// its events come again before it finishes.
fn retried(items: Vec<RunFeed>) -> Vec<RunFeed> {
    let (mut attempt, mut retried) = (Vec::new(), Vec::new());
    for item in items {
        match &item {
            RunFeed::Event(Sequenced { event: Event::TestFinished { .. }, .. }) => retried.append(&mut attempt),
            RunFeed::Event(Sequenced { event, .. }) if of_an_instance(event) => attempt.push(item.clone()),
            _ => {}
        }
        retried.push(item);
    }
    retried
}

const fn of_an_instance(event: &Event) -> bool {
    let (Event::ActionStarted { owner, .. }
    | Event::ActionFinished { owner, .. }
    | Event::Exchanged { owner, .. }
    | Event::CheckEvaluated { owner, .. }
    | Event::Warned { owner, .. }) = event
    else {
        return false;
    };
    matches!(owner, OwnerKey::Instance(_))
}

#[tokio::test]
async fn a_finished_runs_notices_are_shown_on_the_status_line() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Done(report) = &mut item {
            report.notices.push("report junit could not be written: read-only".to_owned());
        }
        tui.update(&Update::Run(item));
    }
    let status = screen(&tui, (140, 24)).lines().nth(1).unwrap_or_default().to_owned();
    assert!(status.ends_with("run #1  warning: report junit could not be written: read-only"), "{status}");
}

#[tokio::test]
async fn tests_skipped_at_run_time_count_as_finished() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let feed = feed_of(&engine().unwrap(), ask).await.unwrap();
    every_test_ending_as_counts_as_finished(tui, feed, TestStatus::Skipped);
}

#[tokio::test]
async fn allowed_failures_count_as_finished() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let feed = feed_of(&engine().unwrap(), ask).await.unwrap();
    every_test_ending_as_counts_as_finished(tui, feed, TestStatus::AllowedFailure);
}

/// `tui`, shown `feed` with every test ending as `status`, counts each one as finished while the
/// run is still going.
fn every_test_ending_as_counts_as_finished(mut tui: Tui, feed: Vec<RunFeed>, status: TestStatus) {
    for mut item in feed {
        if let RunFeed::Event(Sequenced { event: Event::TestFinished { result, .. }, .. }) = &mut item
            && result.instance.is_some()
        {
            result.status = status;
        }
        if !matches!(item, RunFeed::Done(_)) {
            tui.update(&Update::Run(item));
        }
    }
    let status = screen(&tui, SIZE).lines().nth(1).unwrap_or_default().to_owned();
    let counts = status.split_whitespace().nth(1).unwrap_or_default();
    let (finished, planned) = counts.split_once('/').unwrap_or_default();
    assert!(status.starts_with("running ") && planned != "0" && finished == planned, "{status}");
}

/// D1341: a summary that comes after its test's instances shows under the chosen test's checks,
/// and a failed one is counted on the status line.
#[tokio::test]
async fn a_tests_summary_shows_in_its_detail_and_a_failed_one_on_the_status_line() {
    let mut tui = summarised(|summary| summary).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Down]);
    let shown = screen(&tui, (120, 30));
    assert!(shown.lines().nth(1).unwrap_or_default().contains("1 summary failed"), "{shown}");
    for line in
        ["✕ summary  1 instance", "grounded  n         4 rows · 4 samples", "passRate  0.50 [0.15, 0.85] ✕ ≥0.9"]
    {
        assert!(shown.contains(line), "{line} in\n{shown}");
    }
    assert!(shown.contains("expected"), "{shown}");
}

/// D1589: a matrix summary's cells are columns, as many as fit, and `←→` scroll them.
#[tokio::test]
async fn a_matrix_summarys_cells_are_columns_that_scroll_sideways() {
    let mut tui = summarised(|mut summary| {
        let cell = summary.cells.remove(0);
        let labelled = |label: &str| vc_engine::CellSummary { label: label.into(), ..cell.clone() };
        summary.cells = vec![labelled("model=a"), labelled("model=b"), labelled("model=c")];
        summary
    })
    .await
    .unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let wide = screen(&tui, (130, 30));
    assert!(wide.contains("model=a                   model=b") && wide.contains("cells 1–2 of 3 · ←→"), "{wide}");
    press(&mut tui, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);
    let last = screen(&tui, (130, 30));
    assert!(last.contains("cells 3–3 of 3") && !last.contains("model=b"), "the last cell, not past it:\n{last}");
    press(&mut tui, &[KeyCode::Left]);
    assert!(screen(&tui, (130, 30)).contains("cells 2–3 of 3"));
    let narrow = screen(&tui, (40, 30));
    assert!(narrow.contains("model=a\n") || narrow.contains("model=a "), "stacked when narrow:\n{narrow}");
}

/// The Run tab after a run whose failed test has the summary `shaped` makes of [`summary`].
async fn summarised(shaped: impl Fn(vc_engine::SummaryResult) -> vc_engine::SummaryResult) -> Outcome<Tui> {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let mut feed = feed_of(&engine()?, ask).await?;
    let failed = feed.iter().find_map(|item| match item {
        RunFeed::Event(Sequenced { event: Event::TestFinished { result }, .. })
            if result.status == TestStatus::Failed =>
        {
            Some(result.clone())
        }
        _ => None,
    });
    let at = feed.len().saturating_sub(1);
    let event = Event::SummaryFinished { summary: Box::new(shaped(summary(&failed.ok_or("a test failed")?))) };
    feed.insert(at, RunFeed::Event(Sequenced { seq: 999, event }));
    for item in feed {
        tui.update(&Update::Run(item));
    }
    Ok(tui)
}

/// A failed summary of `failed`'s test: one entry, its pass rate under its gate.
fn summary(failed: &vc_engine::TestResult) -> vc_engine::SummaryResult {
    use serde_json::{Number, json};
    use vc_engine::{
        CellSummary, EntrySummary, Failure, Gate, GateVerdict, Judged, Reducer, SampleCounts, Stat, SummaryResult,
        SummaryStatus,
    };
    let number = |value: f64| Number::from_f64(value);
    let stat = Stat {
        reducer: Reducer::PassRate,
        value: number(0.5),
        lo: number(0.15),
        hi: number(0.85),
        se: None,
        n_eff: None,
        k: None,
        df: None,
        pairs: None,
        r: None,
    };
    let counts = SampleCounts { rows: 4, samples: 4, ..SampleCounts::default() };
    let entry = EntrySummary { label: "grounded".into(), counts, stats: vec![stat], groups: vec![], shares: vec![] };
    let gate = Gate {
        target: "scores.grounded.passRate".into(),
        expected: json!({"$gte": 0.9}),
        judged: Judged::Point,
        actual: number(0.5),
        verdict: GateVerdict::Fail,
        code: Some("V5150".into()),
    };
    let cell =
        CellSummary { cell: None, label: String::new(), entries: vec![entry], metrics: vec![], gates: vec![gate] };
    SummaryResult {
        test: failed.test,
        status: SummaryStatus::Failed,
        cells: vec![cell],
        failure: Some(Failure::new("summary.scores.grounded.passRate: expected {\"$gte\":0.9}, got 0.50 (V5150)")),
        planned: 1,
        ran: 1,
        scope: vc_engine::SummaryScope::default(),
    }
}

/// The feed with `transcript` before each test instance that ran an action finishes, in the
/// frame of the instance's first action.
fn conversed(items: Vec<RunFeed>, transcript: &vc_engine::Transcript) -> Vec<RunFeed> {
    let mut started = std::collections::HashMap::new();
    let mut out = Vec::new();
    for item in items {
        if let RunFeed::Event(Sequenced { event: Event::ActionStarted { action, owner }, .. }) = &item {
            started.entry(*owner).or_insert(*action);
        }
        if let RunFeed::Event(Sequenced { event: Event::TestFinished { result }, seq }) = &item {
            let owner = result.instance.map(OwnerKey::Instance);
            if let Some((owner, action)) = owner.and_then(|owner| Some((owner, *started.get(&owner)?))) {
                let event = Event::Conversed { action, owner, transcript: Box::new(transcript.clone()) };
                out.push(RunFeed::Event(Sequenced { seq: *seq, event }));
            }
        }
        out.push(item);
    }
    out
}

#[tokio::test]
async fn the_chosen_tests_conversation_shows_under_its_checks_and_t_opens_its_transcript() {
    let transcript = serde_json::from_value(serde_json::json!({
        "stopped": "answered", "elapsedMs": 900, "opening": "where is 4411",
        "turns": [{"exchange": 0, "text": "", "finishReason": "tool_calls", "model": null, "elapsedMs": 400,
                   "firstTokenMs": null, "usage": {}, "cost": null, "user": null,
                   "tools": [{"id": "c1", "name": "lookup", "args": {}, "result": "shipped", "error": null,
                              "kind": "result", "exchange": null}]}],
        "usage": {}, "cost": null, "user": null,
    }))
    .unwrap();
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for item in conversed(feed_of(&engine().unwrap(), ask).await.unwrap(), &transcript) {
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Enter]);
    let shown = screen(&tui, (90, 24));
    assert!(shown.contains("Conversation · "), "{shown}");
    assert!(shown.contains("1 turn · 1 tool call (lookup) · answered · 900ms"), "{shown}");
    assert!(shown.contains("tool       lookup ← shipped  result"), "{shown}");
    assert_eq!(press(&mut tui, &[KeyCode::Char('t')]), None);
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    assert_snapshot!("run_transcript", screen(&tui, (90, 24)));
    press(&mut tui, &[KeyCode::Enter, KeyCode::Esc]);
    let back = screen(&tui, (90, 24));
    assert!(back.contains("Conversation · ") && back.contains("esc  back"), "esc goes back to the test:\n{back}");
}

#[tokio::test]
async fn a_requests_paraphrase_notes_show_under_it_in_the_requests_pane() {
    let note = serde_json::json!({"pipe": "paraphrase", "api": "rewriters#mini", "model": "mini-1", "variant": 2,
                                  "cached": true, "rewritesHash": "0123456789ab"});
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    let mut noted = false;
    for mut item in feed_of(&engine().unwrap(), ask).await.unwrap() {
        if let RunFeed::Event(Sequenced { event: Event::Exchanged { asked, .. }, .. }) = &mut item
            && !noted
        {
            asked.push(serde_json::from_value(note.clone()).unwrap());
            noted = true;
        }
        tui.update(&Update::Run(item));
    }
    let shown = screen(&tui, (200, 24));
    assert!(
        shown.contains("↳ paraphrase rewriters#mini · variant 2 · mini-1 · cached · rewrites 0123456789ab"),
        "{shown}"
    );
}

/// The feed with its requests sent in another order, as a run of the files side by side sends
/// them: each owner's requests keep their order, the owners come in reverse.
fn owners_reversed(items: &[RunFeed]) -> Vec<RunFeed> {
    let exchanged = |item: &RunFeed| matches!(item, RunFeed::Event(Sequenced { event: Event::Exchanged { .. }, .. }));
    let mut groups: Vec<(OwnerKey, Vec<RunFeed>)> = Vec::new();
    for item in items.iter().filter(|item| exchanged(item)) {
        let RunFeed::Event(Sequenced { event: Event::Exchanged { owner, .. }, .. }) = item else { continue };
        match groups.iter_mut().find(|(own, _)| own == owner) {
            Some((_, group)) => group.push(item.clone()),
            None => groups.push((*owner, vec![item.clone()])),
        }
    }
    let mut reordered = groups.into_iter().rev().flat_map(|(_, group)| group);
    items
        .iter()
        .map(|item| if exchanged(item) { reordered.next().unwrap_or_else(|| item.clone()) } else { item.clone() })
        .collect()
}

/// The feed with each request sent to its own path, `/r0`, `/r1`, … in the order sent.
fn numbered(items: Vec<RunFeed>) -> Vec<RunFeed> {
    let mut sent = 0;
    let mut number = |mut item: RunFeed| {
        if let RunFeed::Event(Sequenced { event: Event::Exchanged { exchange, .. }, .. }) = &mut item {
            if let Ok(uri) = format!("http://x/r{sent}").parse() {
                exchange.request.uri = uri;
            }
            sent += 1;
        }
        item
    };
    items.into_iter().map(&mut number).collect()
}

/// The Requests pane's rows of `shown`.
fn requests(shown: &str) -> Vec<String> {
    let rows = shown.lines().skip_while(|row| !row.contains("┌ Requests")).skip(1);
    rows.map(|row| row.split('│').nth(3).unwrap_or_default().trim().to_owned()).filter(|row| !row.is_empty()).collect()
}

#[tokio::test]
async fn a_finished_runs_requests_are_in_plan_order_however_they_arrived() {
    let ask = press(&mut tui(), &[KeyCode::Char('a')]);
    let feed = numbered(feed_of(&engine().unwrap(), ask).await.unwrap());
    let (mut planned, mut arrived) = (tui(), tui());
    for (shown, items) in [(&mut planned, feed.clone()), (&mut arrived, owners_reversed(&feed))] {
        press(shown, &[KeyCode::Char('a')]);
        for item in items.into_iter().filter(|item| !matches!(item, RunFeed::Done(_))) {
            shown.update(&Update::Run(item));
        }
    }
    let running = (requests(&screen(&planned, SIZE)), requests(&screen(&arrived, SIZE)));
    assert_eq!(running.0.len(), 3, "{running:?}");
    assert_eq!(running.0.iter().rev().cloned().collect::<Vec<_>>(), running.1, "arrival order while running");
    let done = feed.last().cloned().unwrap();
    planned.update(&Update::Run(done.clone()));
    arrived.update(&Update::Run(done));
    let done = (requests(&screen(&planned, SIZE)), requests(&screen(&arrived, SIZE)));
    assert_eq!(done.0, done.1, "plan order once done");
    assert_eq!(done.0, running.0, "the plan's order is the order this feed sent them in");
}

#[tokio::test]
async fn enter_opens_the_chosen_tests_view_and_esc_goes_back() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Down]);
    let tree = screen(&tui, (90, 24));
    assert!(tree.lines().last().unwrap_or_default().contains("⏎  open"), "{tree}");
    press(&mut tui, &[KeyCode::Enter]);
    assert_snapshot!("run_test_view", screen(&tui, (90, 24)));
    press(&mut tui, &[KeyCode::Esc]);
    assert_eq!(screen(&tui, (90, 24)), tree, "esc goes back to the tree as it was");
    assert!(!tui.quitting());
}

#[tokio::test]
async fn esc_closes_the_help_before_it_goes_back() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Enter, KeyCode::Char('?'), KeyCode::Esc]);
    let shown = screen(&tui, (90, 24));
    assert!(!shown.contains("┌ Help") && shown.contains("esc  back"), "the help closed, the Test view stays:\n{shown}");
    press(&mut tui, &[KeyCode::Esc]);
    assert!(screen(&tui, (90, 24)).contains("┌ Tests"), "then esc goes back");
}

#[tokio::test]
async fn the_test_view_shows_its_duration_attempts_and_steps_of_the_last_attempt() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    for mut item in retried(feed_of(&engine().unwrap(), ask).await.unwrap()) {
        if let RunFeed::Event(Sequenced { event: Event::TestFinished { result }, .. }) = &mut item {
            (result.duration, result.attempts) = (std::time::Duration::from_millis(2_160), 2);
        }
        tui.update(&Update::Run(item));
    }
    press(&mut tui, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let shown = screen(&tui, SIZE);
    assert!(shown.contains("services/users/crud.test.yaml:4 · 2.1s · 2 attempts"), "{shown}");
    assert_eq!(shown.matches("✕ call users#create  POST /users  200  0ms").count(), 1, "one attempt's steps:\n{shown}");
}

#[tokio::test]
async fn a_new_run_goes_back_to_the_tree() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    press(&mut tui, &[KeyCode::Down, KeyCode::Enter]);
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    assert!(screen(&tui, (90, 24)).contains("┌ Tests"), "the run's tree is shown");
}

/// D1571: a finished run shows its Overview until a key chooses a test, and the next run shows
/// its own again.
#[tokio::test]
async fn a_finished_run_shows_its_overview_until_a_test_is_chosen() {
    let mut tui = tui();
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    assert!(screen(&tui, SIZE).contains("┌ Overview"));
    press(&mut tui, &[KeyCode::Up]);
    let chosen = screen(&tui, SIZE);
    assert!(!chosen.contains("┌ Overview") && chosen.contains("┌ listsOrders"), "↑ chose the first test:\n{chosen}");
    let ask = press(&mut tui, &[KeyCode::Char('a')]);
    carry(&mut tui, ask).await.unwrap();
    assert!(screen(&tui, SIZE).contains("┌ Overview"), "the next run starts unchosen");
}
