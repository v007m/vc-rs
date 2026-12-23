use std::time::Duration;

use super::{exchange_lines, gone};
use crate::exchange_model::{Body, KeptExchange};

fn exchange() -> KeptExchange {
    let ms = Duration::from_millis;
    KeptExchange {
        request: "POST https://api.test/users".to_owned(),
        request_headers: vec!["content-type: application/json".to_owned()],
        request_body: Body {
            lines: vec!["{".to_owned(), "  \"name\": \"Ada\"".to_owned(), "}".to_owned()],
            size: 14,
            cut: false,
        },
        status: 201,
        response_headers: Vec::new(),
        response_body: Body { lines: vec!["a".repeat(8)], size: 70_000, cut: true },
        phases: [
            ("dns", None),
            ("connect", Some(ms(10))),
            ("tls", None),
            ("first byte", Some(ms(20))),
            ("download", Some(ms(1))),
        ],
        total: ms(31),
        reused: false,
        messages: vec!["+12ms  data: Hi".to_owned()],
        asked: vec!["paraphrase rewriters#mini · variant 2 · cached · rewrites 0123456789ab".to_owned()],
        curl: String::new(),
    }
}

fn text(exchange: &KeptExchange) -> Vec<String> {
    exchange_lines(exchange).iter().map(ToString::to_string).collect()
}

#[test]
fn an_exchange_shows_its_request_response_timing_stream_and_notes_in_turn() {
    assert_eq!(
        text(&exchange()),
        [
            "POST https://api.test/users  201  31ms",
            "",
            "Request",
            "  content-type: application/json",
            "",
            "  {",
            "    \"name\": \"Ada\"",
            "  }",
            "",
            "Response",
            "",
            "  aaaaaaaa",
            "  … cut at 64 KiB of 69 KiB",
            "",
            "Timing",
            "  dns         –",
            "  connect     ███████████████ 10ms",
            "  tls         –",
            "  first byte  ██████████████████████████████ 20ms",
            "  download    █ 1ms",
            "",
            "Stream",
            "  +12ms  data: Hi",
            "",
            "Asked",
            "  paraphrase rewriters#mini · variant 2 · cached · rewrites 0123456789ab",
        ]
    );
}

#[test]
fn an_exchange_no_longer_kept_says_where_to_find_it() {
    let told = |run| gone(run).iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(told(Some(12)), ["not kept; vc history show 12 has it"]);
    assert_eq!(told(None), ["not kept"]);
}
