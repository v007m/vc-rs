use vc_model::{Event, FileId, InstanceId, Plan};

use super::RunOptions;
use super::tests::run;
use crate::fixture::Fixture;

/// Two files: `users.crud`'s one test calls `/slow`, the second file's calls `/users`, so the
/// second finishes first unless it waits for the first.
fn two_files() -> (Fixture, Plan, [FileId; 2]) {
    let mut fixture = Fixture::new();
    let (slow, quick) = (fixture.call("/slow"), fixture.call("/users"));
    let first = fixture.test(vec![slow], None);
    let second = fixture.test(vec![quick], None);
    let other = fixture.test_file("orders.flow");
    fixture.test_mut(second).file = other;
    let mut plan = fixture.plan(&[], &[(first, 1)]);
    let mut later = fixture.plan(&[], &[(second, 1)]).files.remove(0);
    later.id = other;
    later.instances[0].id = InstanceId::new(1);
    plan.files.push(later);
    let file = fixture.file;
    (fixture, plan, [file, other])
}

/// The files of each `FileStarted` and `FileFinished`, in the order published.
fn file_events(events: &[Event]) -> Vec<(&'static str, FileId)> {
    let file_event = |event: &Event| match event {
        Event::FileStarted { file } => Some(("started", *file)),
        Event::FileFinished { file, .. } => Some(("finished", *file)),
        _ => None,
    };
    events.iter().filter_map(file_event).collect()
}

#[tokio::test(start_paused = true)]
async fn files_in_plan_order_start_one_after_another() {
    let (fixture, plan, [first, second]) = two_files();
    let options = RunOptions { in_plan_order: true, ..RunOptions::default() };
    let outcome = run(fixture, plan, options, &[]).await;
    let expected = vec![("started", first), ("finished", first), ("started", second), ("finished", second)];
    assert_eq!(file_events(&outcome.events), expected);
}

#[tokio::test(start_paused = true)]
async fn files_otherwise_start_together_and_the_quick_one_finishes_first() {
    let (fixture, plan, [first, second]) = two_files();
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    let finished: Vec<_> = file_events(&outcome.events).into_iter().filter(|(what, _)| *what == "finished").collect();
    assert_eq!(finished, vec![("finished", second), ("finished", first)]);
}
