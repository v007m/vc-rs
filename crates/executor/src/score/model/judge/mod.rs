//! `judge` (D1236–D1241): a judge api grades the answer against a rubric. `ask` fills the prompt
//! for each call of the mode; `read` reads each answer's verdict, combines each sample's calls
//! through the mode, and scores the mean of the decided samples.

mod conversation;
mod mode;
mod output;
mod prompt;
#[cfg(test)]
pub(super) mod testing;

use serde_json::{Map, Value, json};
use vc_model::{JudgeMode, Rubric, RubricInput};

pub(super) use self::conversation::text as conversation_text;
use self::mode::{Mode, Sample};
pub(in crate::score) use self::output::cut;
use self::output::{Graded, Reading, Weighing};
pub use self::prompt::PROMPT_VERSION;
use self::prompt::{Inputs, Parts};
use super::super::{Scored, read};
use super::{Asks, ModelInput, ModelScorer};
use crate::AiAnswer;

/// The most samples an entry may ask for (D1241; the compiler's V2218 range).
const MAX_SAMPLES: u32 = 32;

/// The `judge` scorer.
#[derive(Debug)]
pub struct RubricJudge;

impl ModelScorer for RubricJudge {
    /// 1 in pairwise mode; otherwise the output's own: 1 for pass or fail, the best label's score,
    /// three quarters up a scale.
    fn default_threshold(&self, input: &ModelInput<'_>) -> f64 {
        match Setup::of(input) {
            Ok(setup) if setup.mode.mode() != JudgeMode::Pairwise => setup.reading.default_threshold(),
            _ => 1.0,
        }
    }

    fn ask(&self, input: &ModelInput<'_>) -> Result<Asks, String> {
        let setup = Setup::of(input)?;
        let calls = setup.mode.calls(&setup.answer, setup.against.as_deref());
        let parts = Parts { rubric: setup.rubric, reading: &*setup.reading, mode: setup.mode, inputs: &setup.inputs };
        Ok(Asks::new(prompt::prompts(&parts, &calls), setup.samples))
    }

    fn read(&self, input: &ModelInput<'_>, answers: &[AiAnswer]) -> Scored {
        Setup::of(input).and_then(|setup| setup.judged(answers)).unwrap_or_else(Scored::Error)
    }
}

/// One entry, read: its rubric, mode, output, inputs and samples.
struct Setup<'a> {
    rubric: &'a Rubric,
    mode: &'static dyn Mode,
    reading: Box<dyn Reading>,
    answer: String,
    against: Option<String>,
    inputs: Inputs,
    samples: u32,
    logprobs: bool,
}

impl<'a> Setup<'a> {
    fn of(input: &ModelInput<'a>) -> Result<Self, String> {
        let rubric = input.rubric.ok_or("the judge score names no rubric")?;
        let config = input.config;
        let word = read::word(config, "mode", JudgeMode::Single.key())?;
        let mode = JudgeMode::from_key(word)
            .ok_or_else(|| format!("`mode` is `{word}`; it takes single, reference, pairwise"))?;
        let mode = mode::mode(mode);
        let against = if mode.needs() == Some("against") { Some(required(config, "against")?) } else { None };
        Ok(Self {
            rubric,
            mode,
            reading: output::reading(&rubric.output),
            answer: read::text(input.of)?,
            against,
            inputs: inputs(rubric, mode, config)?,
            samples: samples(config)?,
            logprobs: read::flag(config, "logprobs", false)?,
        })
    }

    /// The score from the answers, a sample's calls at a time.
    fn judged(&self, answers: &[AiAnswer]) -> Result<Scored, String> {
        let calls = self.mode.calls(&self.answer, self.against.as_deref()).len();
        let wanted = calls.saturating_mul(usize::try_from(self.samples).unwrap_or(usize::MAX));
        if answers.len() != wanted || calls == 0 {
            return Err(format!("expected {wanted} answers from the judge, got {}", answers.len()));
        }
        let (graded, weighing) = self.graded(answers);
        let samples: Vec<Sample> = graded.chunks(calls).map(|chunk| self.mode.combine(chunk)).collect();
        Ok(self.summed(&samples, weighing))
    }

    /// Each answer read, and under `logprobs: true` the worst weighing among them.
    fn graded(&self, answers: &[AiAnswer]) -> (Vec<Graded>, Option<Weighing>) {
        if !self.logprobs {
            return (answers.iter().map(|answer| output::graded(&*self.reading, &answer.text)).collect(), None);
        }
        let weighed: Vec<(Graded, Weighing)> =
            answers.iter().map(|answer| output::weighed(&*self.reading, answer)).collect();
        let worst = weighed.iter().map(|(_, weighing)| *weighing).max();
        (weighed.into_iter().map(|(graded, _)| graded).collect(), worst)
    }

    /// The mean of the decided samples, or `unknown` when none is.
    fn summed(&self, samples: &[Sample], weighing: Option<Weighing>) -> Scored {
        let raw = self.raw(samples, weighing);
        let decided: Vec<(&Sample, f64)> = samples.iter().filter_map(|sample| Some((sample, sample.score?))).collect();
        let Some((first, _)) = decided.first() else {
            let why = samples.first().map_or_else(|| "no sample was decided".to_owned(), Sample::line);
            return Scored::Unknown { reason: why, raw };
        };
        let score = decided.iter().map(|(_, score)| score).sum::<f64>() / count(decided.len());
        let reason = if samples.len() == 1 {
            first.line()
        } else {
            format!("{} (mean {score:.2} of {} decided samples of {})", first.line(), decided.len(), samples.len())
        };
        Scored::Value { score, reason, raw }
    }

    /// `raw.judge`: what identifies the rubric and prompt, and each sample (D1248). The driver
    /// adds the api, the model, the calls, the cost and the tokens. Under `logprobs: true`,
    /// `logprobs` says how the answers were scored: `weighted`, `text` or `missing` (V5149).
    fn raw(&self, samples: &[Sample], weighing: Option<Weighing>) -> Value {
        let samples: Vec<Value> = samples.iter().map(Sample::to_json).collect();
        let mut raw = json!({"judge": {
            "rubric": self.rubric.id.as_str(),
            "rubricHash": rubric_hash(self.rubric),
            "promptVersion": PROMPT_VERSION,
            "mode": self.mode.mode().key(),
            "output": self.reading.kind(),
            "samples": samples,
        }});
        if let (Some(weighing), Some(judge)) = (weighing, raw["judge"].as_object_mut()) {
            let _: Option<Value> = judge.insert("logprobs".to_owned(), json!(weighing.key()));
        }
        raw
    }
}

/// The inputs the rubric and the mode read, rendered; each one they need must be written.
fn inputs(rubric: &Rubric, mode: &dyn Mode, config: &Map<String, Value>) -> Result<Inputs, String> {
    let needs = |input: RubricInput| rubric.needs.contains(&input) || mode.needs() == Some(input.key());
    let text = |input: RubricInput| needs(input).then(|| required(config, input.key())).transpose();
    let contexts = if needs(RubricInput::Contexts) { Some(read::texts(config, "contexts")?) } else { None };
    let criteria = config.get("criteria").map(|value| read::text(value).map_err(|_| "`criteria` is not text"));
    Ok(Inputs {
        question: text(RubricInput::Question)?,
        conversation: text(RubricInput::Conversation)?,
        contexts,
        reference: text(RubricInput::Reference)?,
        criteria: criteria.transpose()?,
    })
}

/// `key` as text, which must be written.
fn required(config: &Map<String, Value>, key: &str) -> Result<String, String> {
    let value = config.get(key).ok_or_else(|| format!("`{key}` is missing"))?;
    read::text(value).map_err(|_| format!("`{key}` is not text"))
}

/// `samples`, 1 when not written; a whole number from 1 to 32.
fn samples(config: &Map<String, Value>) -> Result<u32, String> {
    let number = read::number(config, "samples", Some(1.0))?;
    let whole = (1..=MAX_SAMPLES).find(|whole| (f64::from(*whole) - number).abs() < f64::EPSILON);
    whole.ok_or_else(|| format!("`samples` is {number}; it takes a whole number from 1 to {MAX_SAMPLES}"))
}

/// `n` as a divisor; a count of samples is at most 32.
#[expect(clippy::cast_precision_loss, reason = "at most 32 samples, far inside f64's exact range")]
const fn count(n: usize) -> f64 {
    n as f64
}

/// `b3:` and 12 hex characters of the blake3 of the rubric as the program holds it and the
/// prompt version (D1248): it names the rubric and template, never the filled-in prompt.
fn rubric_hash(rubric: &Rubric) -> String {
    let text = serde_json::to_string(rubric).unwrap_or_default();
    let hash = blake3::hash(format!("{PROMPT_VERSION}\n{text}").as_bytes());
    format!("b3:{}", &hash.to_hex()[..12])
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
