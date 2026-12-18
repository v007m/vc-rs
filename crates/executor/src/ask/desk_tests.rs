use std::time::Duration;

use tokio::task::JoinSet;
use vc_interfaces::VerdictKey;

use super::{Desk, Turn};
use crate::ask::Rewrites;

fn rewrites(word: &str) -> Rewrites {
    Rewrites { texts: vec![Some(word.to_owned()); 5], model: None, cost: Some(3), cached: false }
}

const KEY: VerdictKey = VerdictKey::new([7; 32]);

#[tokio::test]
async fn ten_askers_of_one_text_send_once_and_all_see_the_same_rewrites() {
    let desk = Desk::spawn();
    let Turn::Send(ticket) = desk.ask(KEY).await else { panic!("the first asker sends") };
    let mut waiting = JoinSet::new();
    for _ in 0..9 {
        let desk = desk.clone();
        drop(waiting.spawn(async move { desk.ask(KEY).await }));
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    ticket.done(Ok(rewrites("hi")));
    let mut done = 0;
    while let Some(turn) = waiting.join_next().await {
        let Turn::Done(Ok(got)) = turn.unwrap() else { panic!("a waiter is answered") };
        assert_eq!(got, rewrites("hi"));
        done += 1;
    }
    assert_eq!(done, 9);
    let Turn::Done(Ok(later)) = desk.ask(KEY).await else { panic!("kept for the run") };
    assert_eq!(later, rewrites("hi"));
}

#[tokio::test]
async fn a_dropped_ticket_passes_to_the_next_asker_waiting() {
    let desk = Desk::spawn();
    let Turn::Send(ticket) = desk.ask(KEY).await else { panic!("the first asker sends") };
    let next = tokio::spawn({
        let desk = desk.clone();
        async move { desk.ask(KEY).await }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    drop(ticket);
    let Turn::Send(passed) = next.await.unwrap() else { panic!("the waiter gets the ticket") };
    passed.done(Err("the rewriter failed".to_owned()));
    let Turn::Done(Err(why)) = desk.ask(KEY).await else { panic!("an error is kept for the run") };
    assert_eq!(why, "the rewriter failed");
}

#[tokio::test]
async fn a_dropped_ticket_with_nobody_waiting_frees_the_text() {
    let desk = Desk::spawn();
    let Turn::Send(ticket) = desk.ask(KEY).await else { panic!("the first asker sends") };
    drop(ticket);
    assert!(matches!(desk.ask(KEY).await, Turn::Send(_)), "the next asker sends");
}
