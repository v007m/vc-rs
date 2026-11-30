use vc_executor::EventBus;
use vc_model::{ActionId, Event, Failure, Feed, OwnerKey, Sequenced};

use super::{KEPT, ROOM, SHOWN, Tally, Watch};

fn warned(code: Option<&str>, message: &str) -> Event {
    let warning = Failure::new(message);
    let warning = match code {
        Some(code) => warning.with_code(code.to_owned()),
        None => warning,
    };
    Event::Warned { action: ActionId::new(0), owner: OwnerKey::Run, warning }
}

fn fed(event: Event) -> Feed {
    Feed::Event(Sequenced { seq: 1, event })
}

#[test]
fn counts_each_distinct_warning_most_frequent_first() {
    let mut tally = Tally::default();
    for event in [warned(Some("V5129"), "held"), warned(Some("V5128"), "errors"), warned(Some("V5128"), "errors")] {
        tally.add(fed(event));
    }
    tally.add(fed(warned(None, "plain")));
    assert_eq!(tally.notices(), ["V5128: errors (2 times)", "V5129: held (once)", "plain (once)"]);
}

#[test]
fn names_the_first_ten_and_counts_the_rest_as_one_line() {
    let mut tally = Tally::default();
    for at in 0..SHOWN + 2 {
        (0..=at).for_each(|_| tally.add(fed(warned(Some("V5108"), &format!("read {at:02}")))));
    }
    let notices = tally.notices();
    assert_eq!(notices.len(), SHOWN + 1, "{notices:?}");
    assert_eq!(notices[0], "V5108: read 11 (12 times)", "most frequent first");
    assert_eq!(notices[SHOWN], "3 more warnings like these", "`read 00` once and `read 01` twice");
}

#[test]
fn keeps_a_bounded_number_of_distinct_warnings() {
    let mut tally = Tally::default();
    (0..KEPT + 5).for_each(|at| tally.add(fed(warned(None, &format!("seen {at}")))));
    tally.add(fed(warned(None, "seen 0")));
    assert_eq!((tally.counts.len(), tally.others), (KEPT, 5));
    assert_eq!(tally.notices()[0], "seen 0 (2 times)", "a kept warning still counts");
}

#[test]
fn says_how_many_warnings_the_bus_dropped_and_ignores_other_events() {
    let mut tally = Tally::default();
    tally.add(Feed::Missed { count: 7 });
    tally.add(fed(Event::RunStarted { files: 1, instances: 1 }));
    assert_eq!(tally.notices(), ["7 warnings not counted: they came faster than the run could tally them"]);
}

#[test]
fn a_message_a_terminal_could_act_on_is_made_visible() {
    let mut tally = Tally::default();
    tally.add(fed(warned(Some("V5128"), "red\u{1b}[31m\u{202e}")));
    assert_eq!(tally.notices(), ["V5128: red␛[31m␚ (once)"]);
}

#[tokio::test]
async fn a_watch_counts_every_warning_published_before_it_is_read() {
    let bus = EventBus::spawn();
    let watch = Watch::start(&bus);
    (0..3).for_each(|_| bus.publish(warned(Some("V5128"), "errors")));
    bus.publish(Event::RunStarted { files: 1, instances: 1 });
    assert_eq!(watch.notices(&bus).await, ["V5128: errors (3 times)"]);
}

#[tokio::test]
async fn a_watch_says_how_many_warnings_its_full_feed_dropped_when_none_came_after() {
    let bus = EventBus::spawn();
    let feed = bus.subscribe_to(ROOM, |event| matches!(event, Event::Warned { .. }));
    (0..ROOM + 9).for_each(|_| bus.publish(warned(Some("V5128"), "errors")));
    bus.flush().await;
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let watch = Watch { stop, task: tokio::spawn(super::tally(feed, stopped)) };
    let notices = watch.notices(&bus).await;
    let counted = format!("V5128: errors ({ROOM} times)");
    let missed = "9 warnings not counted: they came faster than the run could tally them";
    assert_eq!(notices, [counted.as_str(), missed], "the bus still owed the count when the run ended");
}

#[tokio::test]
async fn a_watch_with_nothing_published_has_no_notices() {
    let bus = EventBus::spawn();
    assert_eq!(Watch::start(&bus).notices(&bus).await, Vec::<String>::new());
}
