use std::time::Duration;

use serde_json::{Value, json};
use vc_model::{ConnectionInfo, Exchange, RenderedRequest, StreamMessage, Timing};

use super::{TokenTimes, add_speed};
use crate::ai::{AiAnswer, AiMark, AiStreamed, AiUsage};
use crate::fixture::json_response;

const fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// An exchange whose messages arrived at `at` ms, taking `total` ms in all.
fn exchange(at: &[u64], total: u64) -> Exchange {
    let request = RenderedRequest::new(http::Method::POST, "http://x/v1".parse().unwrap());
    let messages = at.iter().map(|&at| StreamMessage { at: ms(at), ..StreamMessage::default() }).collect();
    let timing = Timing { total: ms(total), ..Timing::default() };
    let response = json_response(200, &json!({}));
    Exchange { request, response, timing, connection: ConnectionInfo::default(), messages }
}

/// An answer of `output` tokens, read from messages marked `marks`.
fn read(output: Option<u64>, marks: Vec<AiMark>) -> AiStreamed {
    let usage = AiUsage { output_tokens: output, ..AiUsage::default() };
    AiStreamed { answer: AiAnswer { usage, ..AiAnswer::default() }, marks }
}

const STREAM: [AiMark; 7] = [
    AiMark::Nothing,
    AiMark::Reasoning,
    AiMark::Reasoning,
    AiMark::Answer,
    AiMark::Answer,
    AiMark::Answer,
    AiMark::Nothing,
];

#[test]
fn the_first_token_counts_reasoning_the_first_answer_token_does_not_and_the_rest_span_first_to_last() {
    let times = TokenTimes::of(&STREAM, &exchange(&[0, 10, 20, 30, 40, 50, 60], 70));
    assert_eq!(times, TokenTimes { first: Some(ms(10)), first_answer: Some(ms(30)), last: Some(ms(50)) });
    assert_eq!(times.per_token(Some(5)), Some(ms(10)), "40ms over 4 gaps");
    assert_eq!(times.rate(Some(5)), Some(100.0), "4 tokens in 40ms");
}

#[test]
fn per_token_and_rate_are_null_with_one_token_or_no_count_and_rate_when_all_came_at_once() {
    let times = TokenTimes::of(&STREAM, &exchange(&[0, 10, 20, 30, 40, 50, 60], 70));
    for output in [None, Some(0), Some(1)] {
        assert_eq!((times.per_token(output), times.rate(output)), (None, None), "{output:?} tokens");
    }
    let at_once = TokenTimes::of(&STREAM, &exchange(&[0, 10, 10, 10, 10, 10, 10], 70));
    assert_eq!((at_once.per_token(Some(5)), at_once.rate(Some(5))), (Some(Duration::ZERO), None));
    let unmarked = TokenTimes::of(&[AiMark::Nothing; 2], &exchange(&[0, 10], 20));
    assert_eq!((unmarked, unmarked.rate(Some(5))), (TokenTimes::default(), None));
}

fn root(streamed: bool) -> Value {
    let mut root = json!({"status": 200, "timing": {"total": 70.0}});
    if streamed {
        root["messages"] = json!([]);
    }
    root
}

#[test]
fn a_stream_gains_the_token_timings_and_rate_in_milliseconds_or_null() {
    let exchange = exchange(&[0, 10, 20, 30, 40, 50, 60], 70);
    let mut streamed = root(true);
    add_speed(&mut streamed, &exchange, Some(&read(Some(5), STREAM.to_vec())));
    let timing = json!({"total": 70.0, "firstToken": 10.0, "firstAnswerToken": 30.0, "perToken": 10.0});
    assert_eq!((&streamed["timing"], &streamed["rate"]), (&timing, &json!({"outputTokens": 100.0})));
    let mut unread = root(true);
    add_speed(&mut unread, &exchange, None);
    let nulls = json!({"total": 70.0, "firstToken": null, "firstAnswerToken": null, "perToken": null});
    assert_eq!((&unread["timing"], &unread["rate"]), (&nulls, &json!({"outputTokens": null})));
}

#[test]
fn a_whole_body_s_rate_is_its_output_over_the_total_time_and_it_gains_no_token_timings() {
    let mut whole = root(false);
    add_speed(&mut whole, &exchange(&[], 2000), Some(&read(Some(10), Vec::new())));
    assert_eq!((&whole["timing"], &whole["rate"]), (&json!({"total": 70.0}), &json!({"outputTokens": 5.0})));
    for (output, total) in [(None, 2000), (Some(10), 0)] {
        let mut whole = root(false);
        add_speed(&mut whole, &exchange(&[], total), Some(&read(output, Vec::new())));
        assert_eq!(whole["rate"], json!({"outputTokens": null}), "{output:?} tokens in {total}ms");
    }
}
