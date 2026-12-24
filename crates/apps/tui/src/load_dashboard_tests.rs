use ratatui::text::Line;
use vc_engine::{HostStats, LoadBreach, LoadReport};

use super::{error_rate, live_kpis, live_notes, report_kpis, report_notes};
use crate::load_screen::Tick;
use crate::theme;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

fn tick(errors: u64, breaching: &[&str]) -> Tick {
    let breaching = breaching.iter().map(|name| (*name).to_owned()).collect();
    Tick { second: 11, users: 110, rps: 440, latencies: [41, 124, 239], errors, breaching, host: HostStats::default() }
}

#[test]
fn the_live_kpis_are_the_newest_seconds_with_its_error_rate() {
    assert_eq!(
        text(&live_kpis(&tick(3, &[]))),
        "   11s  110 users  440 rps  p50 41 ms  p95 124 ms  p99 239 ms  3 errors  0.6% errors"
    );
    assert_eq!(live_kpis(&tick(3, &[])).spans[2].style, theme::FAIL);
    assert_eq!(live_kpis(&tick(0, &[])).spans[2].style, theme::DIM);
    assert_eq!((error_rate(1, 3), error_rate(0, 0), error_rate(5, 5)), ("33.3%".into(), "–".into(), "100.0%".into()));
}

#[test]
fn the_live_notes_say_what_breaches_and_the_host_figures_told() {
    assert_eq!(text(&live_notes(&tick(0, &[]))), "thresholds holding");
    let mut busy = tick(0, &["p95", "errors"]);
    let mut host = HostStats::default();
    (host.cpu_percent, host.memory_bytes, host.late) = (Some(380), Some(512 * 1024 * 1024), 3);
    busy.host = host;
    let notes = live_notes(&busy);
    assert_eq!(text(&notes), "breaching: p95, errors  host cpu 380% · memory 512 MiB · 3 late");
    assert_eq!(notes.spans[0].style, theme::WARN);
}

#[test]
fn once_over_the_kpis_and_thresholds_are_the_whole_runs() {
    let mut report = LoadReport::default();
    (report.seconds, report.iterations, report.errors, report.rps) = (30, 1_200, 6, 40.0);
    (report.p50_ms, report.p95_ms, report.p99_ms) = (31.0, 88.4, 140.0);
    assert_eq!(text(&report_kpis(&report)), "30 s  40.0 rps  p50 31 ms  p95 88 ms  p99 140 ms  6 errors  0.5% errors");
    assert_eq!(text(&report_notes(&report)), "thresholds held");
    let mut breach = LoadBreach::default();
    (breach.metric, breach.test, breach.shown) =
        ("p95".into(), Some("users.crud#getsUser".into()), "45.5 ms ($lt 30 ms)".into());
    report.breaches = vec![breach];
    let notes = report_notes(&report);
    assert_eq!(text(&notes), "breached users.crud#getsUser: p95 at 45.5 ms ($lt 30 ms)");
    assert_eq!(notes.style, theme::FAIL);
}
