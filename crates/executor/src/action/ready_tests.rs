use std::sync::Arc;

use vc_interfaces::{Transport, TransportError};
use vc_model::{Ready, Template};
use vc_testkit::{FakeTransport, status};

use super::readiness;
use crate::action::background::process_fakes::FakeProcess;

fn transport(transport: FakeTransport) -> Arc<dyn Transport> {
    Arc::new(transport)
}

/// Whether `ready`, written as `written`, holds for `process` at its next look.
async fn holds(ready: &Ready, written: &str, process: &FakeProcess) -> bool {
    let transport = transport(FakeTransport::scripted(vec![Ok(status(503)), Ok(status(204))]));
    let readiness = readiness(ready, written.to_owned(), Some(&transport)).unwrap();
    let _looked = vc_interfaces::RunningProcess::running(process);
    readiness.holds(process).await
}

#[tokio::test]
async fn a_log_holds_once_the_text_shows_in_stdout_or_stderr() {
    let process = FakeProcess { up_at: Some(2), ..FakeProcess::default() };
    let log = Ready::Log(Template::default());
    assert!(!holds(&log, "up on 8080", &process).await, "not yet written");
    assert!(holds(&log, "up on 8080", &process).await);
    assert!(holds(&log, "warming", &FakeProcess::default()).await, "stderr counts too");
    assert!(!holds(&log, "Up On", &FakeProcess::default()).await, "case counts");
}

#[tokio::test]
async fn a_port_holds_once_the_program_listens_on_it() {
    let process = FakeProcess { up_at: Some(2), ..FakeProcess::default() };
    let port = Ready::Port(Template::default());
    assert!(!holds(&port, "8080", &process).await);
    assert!(holds(&port, " 8080 ", &process).await);
    assert!(!holds(&port, "8081", &process).await);
}

#[tokio::test]
async fn a_url_holds_once_a_get_answers_2xx() {
    let fake = FakeTransport::scripted(vec![
        Ok(status(503)),
        Err(TransportError::Timeout { after: std::time::Duration::from_secs(1) }),
        Ok(status(204)),
    ]);
    let asked = transport(fake.clone());
    let url = readiness(&Ready::Url(Template::default()), "http://localhost:8080/health".to_owned(), Some(&asked));
    let url = url.unwrap();
    let process = FakeProcess::default();
    let looks = [url.holds(&process).await, url.holds(&process).await, url.holds(&process).await];
    assert_eq!((looks, fake.calls()), ([false, false, true], 3));
}

#[test]
fn a_port_or_a_url_that_is_not_one_is_refused_with_what_was_written() {
    let port = |written: &str| readiness(&Ready::Port(Template::default()), written.to_owned(), None).err();
    for bad in ["0", "65536", "http", "-1", ""] {
        assert_eq!(port(bad).unwrap(), format!("`ready.port` is `{bad}`, which is not a port from 1 to 65535"));
    }
    let asked = transport(FakeTransport::scripted(Vec::new()));
    let url = |written: &str| readiness(&Ready::Url(Template::default()), written.to_owned(), Some(&asked)).err();
    assert_eq!(url("/health").unwrap(), "`ready.url` is `/health`; write an absolute http or https url");
    assert_eq!(url("ftp://h/x").unwrap(), "`ready.url` is `ftp://h/x`; write an absolute http or https url");
    assert_eq!(url("http://a b").unwrap(), "`ready.url` is `http://a b`, which is not a url");
    assert!(url("https://localhost:9/").is_none());
}

#[test]
fn a_url_with_no_transport_is_refused() {
    let found = readiness(&Ready::Url(Template::default()), "http://localhost/".to_owned(), None).err();
    assert_eq!(found.unwrap(), "a `ready.url` needs an HTTP transport, and this run has none");
}
