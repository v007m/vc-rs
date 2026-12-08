use std::sync::Arc;

use vc_testkit::{FakeTransport, FakeVcs, MemoryEnvironment, MemorySources, RecordingTransport, status};

use crate::sample::builder;
use crate::{Engine, ExplainRequest};

const CONFIG: &str = concat!(
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n",
    "alerts:\n  - on: [failed]\n    notify:\n",
    "      - webhook: {url: 'http://127.0.0.1:9/hook'}\n",
    "      - pagerduty: {routingKey: '${secret.PD_KEY}'}\n",
);

/// An engine whose transport records every send, over a project whose `PD_KEY` is not set.
fn engine(config: &str) -> (Engine, vc_testkit::Recordings) {
    let schema: (&str, &[u8]) = (".env.schema", b"# @sensitive\nPD_KEY=\n");
    let sources = MemorySources::new(&[("vibranium.config.yaml", config.as_bytes()), schema]);
    let (transport, sent) = RecordingTransport::new(Arc::new(FakeTransport::new(|_, _| Ok(status(200)))));
    let engine = builder(FakeVcs::default())
        .sources(Arc::new(sources))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .transport(Arc::new(transport))
        .build()
        .unwrap();
    (engine, sent)
}

#[test]
fn a_dry_run_shows_each_channel_as_written_and_sends_and_reads_nothing() {
    let (engine, sent) = engine(CONFIG);
    let request = ExplainRequest { profiles: Vec::new(), sets: Vec::new() };
    let previews = engine.preview_alerts(&request).unwrap();
    let shown: Vec<_> =
        previews.iter().map(|p| (p.rule, p.channel.as_str(), p.endpoint.as_str(), p.error.is_none())).collect();
    assert_eq!(
        shown,
        [(1, "webhook", "http://127.0.0.1:9/hook", true), (1, "pagerduty", "the PagerDuty Events API", true)]
    );
    let key = previews[1].body["routing_key"].as_str().unwrap_or_default();
    assert_eq!(key, "${secret.PD_KEY}", "the secret is shown as written, not read: {:?}", previews[1].body);
    assert_eq!(previews[0].body["reportFormat"], "CTRF");
    assert!(sent.take().is_empty(), "nothing was posted");
}

#[test]
fn a_channel_that_does_not_exist_is_refused_in_its_block_and_the_rest_still_show() {
    let config = CONFIG.replace("      - webhook:", "      - carrierPigeon: {url: x}\n      - webhook:");
    let (engine, _) = engine(&config);
    let request = ExplainRequest { profiles: Vec::new(), sets: Vec::new() };
    let previews = engine.preview_alerts(&request).unwrap();
    assert_eq!(previews.len(), 3);
    assert!(previews[0].error.as_deref().is_some_and(|error| error.contains("carrierPigeon")), "{previews:?}");
    assert!(previews[1].error.is_none() && previews[2].error.is_none());
}
