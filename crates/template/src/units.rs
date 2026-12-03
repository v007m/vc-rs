use serde_json::Number;
use vc_diagnostics::{Diagnostic, Fix, TextEdit};
use vc_model::{Duration, Size, SourceSpan, StatusPattern};

use crate::codes;

/// Duration units and their length in milliseconds.
const DURATION_UNITS: &[(&str, u64)] = &[("ms", 1), ("s", 1_000), ("m", 60_000), ("h", 3_600_000), ("d", 86_400_000)];
/// Size units and their bytes; `kb` is 1024 bytes, and `kib`, `mib` and `gib` spell the same.
const SIZE_UNITS: &[(&str, u64)] = &[
    ("b", 1),
    ("kb", 1 << 10),
    ("mb", 1 << 20),
    ("gb", 1 << 30),
    ("kib", 1 << 10),
    ("mib", 1 << 20),
    ("gib", 1 << 30),
];

/// Parses a duration written with its units: `250ms`, `2s`, `1m`, `12h`, `2d`, or several from
/// the largest to the smallest, `1m30s`.
///
/// # Errors
///
/// V2301 when the text is not that. A bare number gets two suggested fixes: add `ms` or add `s`.
pub fn parse_duration(text: &str, span: SourceSpan) -> Result<Duration, Box<Diagnostic>> {
    let millis = compound(text).ok_or_else(|| {
        let diagnostic = Diagnostic::new(codes::UNIT, span, format!("invalid duration `{text}`"))
            .help("write a whole number and a unit: `250ms`, `2s`, `1m`, `12h` or `2d`, or several: `1m30s`");
        Box::new(["ms", "s"].iter().filter_map(|unit| bare(text, unit, span)).fold(diagnostic, Diagnostic::fix))
    })?;
    Ok(Duration::new(std::time::Duration::from_millis(millis)))
}

/// Parses a size written with its unit: `512b`, `4kb`, `1mb`, `2gb` (powers of 1024), or `kib`,
/// `mib`, `gib` for the same.
///
/// # Errors
///
/// V2301 when the text is not a whole number followed by one of those units. A bare
/// number gets a certain fix that adds `b`.
pub fn parse_size(text: &str, span: SourceSpan) -> Result<Size, Box<Diagnostic>> {
    with_unit(text, SIZE_UNITS).map(Size::from_bytes).ok_or_else(|| {
        let diagnostic = Diagnostic::new(codes::UNIT, span, format!("invalid size `{text}`"))
            .help("write a whole number and a unit: `512b`, `4kb`, `1mb` or `2gb`");
        Box::new(match bare(text, "b", span) {
            Some(fix) => diagnostic.fix(Fix::certain(fix.title, fix.edits)),
            None => diagnostic,
        })
    })
}

/// A fix, to confirm, that adds `unit` to a bare whole number.
fn bare(text: &str, unit: &str, span: SourceSpan) -> Option<Fix> {
    let bare = text.bytes().all(|b| b.is_ascii_digit()) && text.parse::<u64>().is_ok();
    bare.then(|| Fix::suggested(format!("Write {text}{unit}"), vec![TextEdit::replace(span, format!("{text}{unit}"))]))
}

/// Parses a rate as a share from 0 to 1, written as a percentage from `0%` to `100%` (`1%`,
/// `0.5%`).
///
/// # Errors
///
/// V2301 when the text is not a percentage in range. A share (`0.01`) gets a certain fix to
/// the percentage (`1%`).
pub fn parse_rate(text: &str, span: SourceSpan) -> Result<Number, Box<Diagnostic>> {
    let share = |digits: &str, scale: f64| {
        decimal(digits).map(|value| value / scale).filter(|share| (0.0..=1.0).contains(share))
    };
    let parsed = text.strip_suffix('%').and_then(|digits| share(digits, 100.0)).and_then(Number::from_f64);
    parsed.ok_or_else(|| {
        let diagnostic = Diagnostic::new(codes::UNIT, span, format!("invalid rate `{text}`"))
            .help("write a percentage from 0% to 100%: `1%`");
        Box::new(match share(text, 1.0) {
            Some(share) => diagnostic.fix(percent(text, share, span)),
            None => diagnostic,
        })
    })
}

/// The certain fix that writes the share `value`, written as `text`, as a percentage.
fn percent(text: &str, value: f64, span: SourceSpan) -> Fix {
    let written = format!("{:.6}", value * 100.0);
    let written = format!("{}%", written.trim_end_matches('0').trim_end_matches('.'));
    Fix::certain(format!("Write {text} as {written}"), vec![TextEdit::replace(span, written)])
}

/// An unsigned decimal number: digits and at most one point.
fn decimal(text: &str) -> Option<f64> {
    let plain = text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
    if plain { text.parse().ok() } else { None }
}

/// The help of an invalid status: what is written, and for a `200-204` range, what to write instead.
fn status_help(text: &str) -> &'static str {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let range = text.split_once('-').is_some_and(|(low, high)| digits(low) && digits(high));
    if range {
        "a range is not a status: write a list such as `[200, 201, 204]`, `{$gte: 200, $lte: 204}`, or a class such as `2xx`"
    } else {
        "write a code from 100 to 599 or a class from 1xx to 5xx; on a `grpc` api, a gRPC code by name (`NOT_FOUND`) or from 0 to 16"
    }
}

/// Parses an expected status: a code from 100 to 599 (`201`), a class (`2xx`), or a gRPC code
/// by name or number (`NOT_FOUND`, `5`), which only a `grpc` api answers with (D808).
///
/// # Errors
///
/// V2303 for anything else.
pub fn parse_status(text: &str, span: SourceSpan) -> Result<StatusPattern, Box<Diagnostic>> {
    StatusPattern::parse(text).ok_or_else(|| {
        let diagnostic =
            Diagnostic::new(codes::STATUS, span, format!("invalid status `{text}`")).help(status_help(text));
        let lower = text.to_ascii_lowercase();
        let class = text != lower && matches!(StatusPattern::parse(&lower), Some(StatusPattern::Class(_)));
        let fix = Fix::certain(format!("Write {lower}"), vec![TextEdit::replace(span, lower)]);
        Box::new(if class { diagnostic.fix(fix) } else { diagnostic })
    })
}

fn with_unit(text: &str, units: &[(&str, u64)]) -> Option<u64> {
    let (millis, _, rest) = segment(text, units)?;
    rest.is_empty().then_some(millis)
}

/// One or more `<number><unit>` segments, the units from the largest to the smallest: `1m30s`.
fn compound(text: &str) -> Option<u64> {
    let (mut rest, mut total, mut last) = (text, 0_u64, u64::MAX);
    loop {
        let (millis, scale, tail) = segment(rest, DURATION_UNITS)?;
        if scale >= last {
            return None;
        }
        (rest, total, last) = (tail, total.checked_add(millis)?, scale);
        if rest.is_empty() {
            return Some(total);
        }
    }
}

/// The first `<number><unit>` of `text`: its value in the unit's base, the unit's scale and
/// what follows.
fn segment<'a>(text: &'a str, units: &[(&str, u64)]) -> Option<(u64, u64, &'a str)> {
    let (number, tail) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let (unit, rest) = tail.split_at(tail.find(|c: char| c.is_ascii_digit()).unwrap_or(tail.len()));
    let scale = units.iter().find(|(name, _)| *name == unit)?.1;
    Some((number.parse::<u64>().ok()?.checked_mul(scale)?, scale, rest))
}
