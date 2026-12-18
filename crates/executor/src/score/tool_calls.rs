//! `toolCalls` (D1201): whether one turn's tool calls are the expected ones, as BFCL's AST check
//! judges them: each expected call meets a distinct call and, unless `allowExtra`, none is left
//! over. All or nothing.

use serde_json::{Value, json};

use super::calls::{self, Call};
use super::{ScoreInput, Scored, Scorer, read};

/// How an `order` pairs expected calls with sent ones.
type Pair = fn(&[Call], &[Call]) -> Vec<Option<usize>>;

/// Each `order` by name: `any` pairs them as BFCL's parallel check does, `strict` in order.
const ORDERS: [(&str, Pair); 2] = [("any", calls::paired), ("strict", calls::in_order)];

/// The `toolCalls` scorer.
#[derive(Debug)]
pub struct ToolCalls;

impl Scorer for ToolCalls {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let expected = calls::expected(input.config)?;
    let sent = calls::sent(input.of, false)?;
    let pair = order(input)?;
    let allow_extra = read::flag(input.config, "allowExtra", false)?;
    let pairs = pair(&expected, &sent);
    let matched = pairs.iter().flatten().count();
    let extra = sent.len() - matched;
    let whys: Vec<Option<String>> =
        expected.iter().zip(&pairs).map(|(call, at)| at.is_none().then(|| why(call, &sent, &pairs))).collect();
    let missed = whys.iter().enumerate().find_map(|(at, why)| why.as_ref().map(|why| (at, why)));
    let holds = missed.is_none() && (allow_extra || extra == 0);
    let reason = match missed {
        Some((at, why)) => format!("expected call {} (`{}`) was not made: {why}", at + 1, expected[at].name),
        None if !holds => format!("{extra} call(s) beyond `expected` were made"),
        None if expected.is_empty() => "no tool was called, as expected".to_owned(),
        None => format!("each of the {} expected call(s) was made", expected.len()),
    };
    let rows = expected.iter().zip(pairs).zip(whys);
    let rows: Vec<Value> =
        rows.map(|((call, at), why)| json!({ "expected": call.name, "matched": at, "why": why })).collect();
    Ok(Scored::binary(holds, reason, json!({ "calls": rows, "extra": extra })))
}

/// The entry's `order`, `any` when it names none.
fn order(input: &ScoreInput<'_>) -> Result<Pair, String> {
    let word = read::word(input.config, "order", "any")?;
    ORDERS.into_iter().find(|(name, _)| *name == word).map(|(_, pair)| pair).ok_or_else(|| {
        let names: Vec<&str> = ORDERS.iter().map(|(name, _)| *name).collect();
        format!("`order` is `{word}`; it takes {}", names.join(", "))
    })
}

/// Why `call` met no sent call: what the first unpaired call to its tool lacks, or that its tool
/// was not called. It names arguments, never their values.
fn why(call: &Call, sent: &[Call], pairs: &[Option<usize>]) -> String {
    let free = sent.iter().enumerate().filter(|(at, _)| !pairs.contains(&Some(*at))).map(|(_, sent)| sent);
    let mut named = free.filter(|sent| sent.name == call.name).peekable();
    if named.peek().is_none() {
        return format!("no call to `{}` was left to match", call.name);
    }
    named.find_map(|sent| calls::unmet(call, sent)).unwrap_or_else(|| "its calls came out of order".to_owned())
}

#[cfg(test)]
#[path = "tool_calls_tests.rs"]
mod tests;
