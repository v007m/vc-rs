//! A looped call's conversation in its wire form (D1368): each turn, its tools and the totals.
//! Usage, arguments and results travel as JSON text, the stop word and a tool's kind as their
//! written words. The run's redactor masked it before it reached here.

use serde_json::{Number, Value};
use vc_model::{ToolRecord, Transcript, TranscriptTurn, UserLine, UserSpend};

use crate::results::v1 as wire;

impl From<&Transcript> for wire::Transcript {
    fn from(transcript: &Transcript) -> Self {
        Self {
            stopped: transcript.stopped.key().to_owned(),
            elapsed_ms: transcript.elapsed_ms,
            opening: transcript.opening.clone(),
            turns: transcript.turns.iter().map(turn).collect(),
            usage: text(&transcript.usage),
            cost: float(transcript.cost.as_ref()),
            user: transcript.user.as_ref().map(spend),
        }
    }
}

fn turn(turn: &TranscriptTurn) -> wire::TranscriptTurn {
    wire::TranscriptTurn {
        exchange: turn.exchange,
        text: turn.text.clone(),
        finish_reason: turn.finish_reason.clone(),
        model: turn.model.clone(),
        elapsed_ms: turn.elapsed_ms,
        first_token_ms: turn.first_token_ms,
        usage: text(&turn.usage),
        cost: float(turn.cost.as_ref()),
        tools: turn.tools.iter().map(tool).collect(),
        user: turn.user.as_ref().map(line),
    }
}

fn tool(tool: &ToolRecord) -> wire::ToolRecord {
    wire::ToolRecord {
        id: tool.id.clone(),
        name: tool.name.clone(),
        args: text(&tool.args),
        result: text(&tool.result),
        error: tool.error.clone(),
        kind: tool.kind.map(|kind| kind.key().to_owned()),
        exchange: tool.exchange,
    }
}

fn line(line: &UserLine) -> wire::UserLine {
    wire::UserLine { text: line.text.clone(), usage: text(&line.usage), cost: float(line.cost.as_ref()) }
}

fn spend(spend: &UserSpend) -> wire::UserSpend {
    wire::UserSpend { turns: spend.turns, usage: text(&spend.usage), cost: float(spend.cost.as_ref()) }
}

fn text(value: &Value) -> String {
    value.to_string()
}

fn float(number: Option<&Number>) -> Option<f64> {
    number.and_then(Number::as_f64)
}

#[cfg(test)]
#[path = "convert_transcript_tests.rs"]
mod tests;
