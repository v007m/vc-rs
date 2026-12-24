//! The Load tab's dashboard lines (D1572, D1591): a KPI row (users, rps, p50, p95, p99, errors
//! and the error rate) of the newest second while the run goes and of the whole run once it is
//! over, and a line of the thresholds breaching, or breached at the end, with the generator's
//! host figures when told (D677).

use ratatui::text::{Line, Span};
use vc_engine::{HostStats, LoadReport};

use crate::load_screen::Tick;
use crate::theme::{self, clean};

/// `   11s  110 users  440 rps  p50 41 ms  p95 124 ms  p99 239 ms  1 error  0.2% errors`.
pub fn live_kpis(tick: &Tick) -> Line<'static> {
    let [p50, p95, p99] = tick.latencies;
    let lead = format!("{:>5}s  {}  {} rps  ", tick.second, counted(u64::from(tick.users), "user"), tick.rps);
    let rate = error_rate(tick.errors, tick.rps);
    kpis(lead, [p50, p95, p99].map(|ms| ms.to_string()), (tick.errors, rate))
}

/// `30 s  40.0 rps  p50 31 ms  p95 88 ms  p99 140 ms  6 errors  0.5% errors`, the rate over every
/// iteration (the Summary pane counts them).
pub fn report_kpis(report: &LoadReport) -> Line<'static> {
    let lead = format!("{} s  {:.1} rps  ", report.seconds, report.rps);
    let rate = error_rate(report.errors, report.iterations);
    let latencies = [report.p50_ms, report.p95_ms, report.p99_ms].map(|ms| format!("{ms:.0}"));
    kpis(lead, latencies, (report.errors, rate))
}

/// The KPI row: `lead`, the percentiles, then the errors and their rate.
fn kpis(lead: String, [p50, p95, p99]: [String; 3], (errors, rate): (u64, String)) -> Line<'static> {
    let failing = if errors == 0 { theme::DIM } else { theme::FAIL };
    Line::from(vec![
        Span::raw(lead),
        Span::styled(format!("p50 {p50} ms  p95 {p95} ms  p99 {p99} ms  "), theme::INFO),
        Span::styled(format!("{}  {rate} errors", counted(errors, "error")), failing),
    ])
}

/// `0.7%` of `of`, or `–` when nothing ran.
fn error_rate(errors: u64, of: u64) -> String {
    if of == 0 {
        return "–".to_owned();
    }
    let tenths = errors.saturating_mul(1_000) / of;
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// The thresholds breaching in the newest second, or that they hold, then the host's figures.
pub fn live_notes(tick: &Tick) -> Line<'static> {
    let mut spans = if tick.breaching.is_empty() {
        vec![Span::styled("thresholds holding", theme::DIM)]
    } else {
        vec![Span::styled(format!("breaching: {}", tick.breaching.join(", ")), theme::WARN)]
    };
    let host = host_text(&tick.host);
    spans.extend((!host.is_empty()).then(|| Span::styled(format!("  host {host}"), theme::DIM)));
    Line::from(spans)
}

/// The thresholds the whole run breached, as the summary words them, or that they held.
pub fn report_notes(report: &LoadReport) -> Line<'static> {
    if report.breaches.is_empty() {
        return Line::styled("thresholds held", theme::PASS);
    }
    let breached: Vec<String> = report.breaches.iter().map(|breach| clean(&breach.line())).collect();
    Line::styled(breached.join(" · "), theme::FAIL)
}

/// `cpu 42% · memory 512 MiB · 1204 connections · 3 late`, each figure only when told; `late`
/// only when some iteration was.
fn host_text(host: &HostStats) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.extend(host.cpu_percent.map(|cpu| format!("cpu {cpu}%")));
    parts.extend(host.memory_bytes.map(|bytes| format!("memory {} MiB", bytes / (1024 * 1024))));
    parts.extend(host.connections.map(|open| counted(open, "connection")));
    parts.extend((host.late > 0).then(|| format!("{} late", host.late)));
    parts.join(" · ")
}

/// `1 user`, `50 users`.
pub fn counted(count: u64, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

#[cfg(test)]
#[path = "load_dashboard_tests.rs"]
mod tests;
