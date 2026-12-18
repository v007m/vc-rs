//! The async driver of a call's plugin scores (D1407): every entry of the call is asked at once,
//! each in turn: `unknown` in a load run (D1410), its scorer looked up, its inputs masked by the
//! rules unless its plugin is granted `redacted: false` (D1401), the verdict kept for the same
//! params read back (D1408), the run's budget booked for no calls (D1409), a permit of the
//! plugin's per-host limit held, and `scorer/score` called within the manifest's `timeout`.
//! A plugin that fails, stalls or is missing gives `error`, never `unknown` (D1404).

use std::sync::Arc;

use serde_json::{Map, Number, Value, json};
use tokio::task::JoinSet;
use tokio::time::Instant;
use vc_diagnostics::Code;
use vc_interfaces::VerdictStore;
use vc_model::{CheckResult, Failure, PluginScoreRef};

use super::entry::{Entry, Read, is_data};
use super::{Answerer, ScorerPlugin, recall, request, scored};
use crate::ai::usd_picodollars;
use crate::score::Scored;
use crate::score::model::{Booking, Judged, ModelScoring, over_budget, recalled, remember, settle, spent};
use crate::{HostLimits, Redactor};

/// The method a scorer plugin answers.
const METHOD: &str = "scorer/score";

/// Why a load run's plugin scores are `unknown`.
const LOAD: &str = "plugin scores are not judged in a load run";

/// What asking a call's plugins needs: the run's scoring, its per-host limits and its redactor.
#[derive(Clone)]
pub struct Asker {
    scoring: Option<ModelScoring>,
    limits: HostLimits,
    redactor: Arc<Redactor>,
}

impl Asker {
    /// Asks with `scoring`, holding `limits`' permits and masking with `redactor`.
    pub const fn new(scoring: Option<ModelScoring>, limits: HostLimits, redactor: Arc<Redactor>) -> Self {
        Self { scoring, limits, redactor }
    }

    /// Asks every plugin of `entries` at once, and settles each check in `results`, which
    /// [`crate::check::evaluate`] gave for the same checks; gives the warnings raised (V5148).
    pub async fn drive(&self, entries: Vec<Entry>, results: &mut [CheckResult]) -> Vec<Failure> {
        let mut asking = JoinSet::new();
        for entry in entries {
            let asker = self.clone();
            drop(asking.spawn(async move {
                let (judged, threshold) = asker.scored(&entry).await;
                (entry, judged, threshold)
            }));
        }
        let mut done = Vec::new();
        while let Some(joined) = asking.join_next().await {
            done.extend(joined.ok());
        }
        done.sort_by_key(|(entry, ..)| entry.at);
        let mut warnings = Vec::new();
        for (entry, judged, threshold) in done {
            let Some(result) = results.get_mut(entry.at) else { continue };
            let label = vc_model::check_label(result);
            warnings.extend(judged.refused.as_deref().map(|reason| spent(&label, reason)));
            settle::settle(result, &entry.spec, (judged.scored, threshold));
        }
        warnings
    }

    /// What `entry`'s plugin makes of it, and the threshold in force: the entry's, else the
    /// manifest's (D1403).
    async fn scored(&self, entry: &Entry) -> (Judged, f64) {
        let written = entry.spec.threshold.as_ref().and_then(Number::as_f64);
        if self.scoring.as_ref().is_some_and(ModelScoring::load) {
            return (Judged::from(unjudged(&entry.plugin, LOAD)), written.unwrap_or(f64::NAN));
        }
        let scorer = match self.scorer(&entry.plugin) {
            Ok(scorer) => scorer,
            Err(why) => return (Judged::from(Scored::Error(why)), f64::NAN),
        };
        let threshold = written.unwrap_or_else(|| scorer.decl().default_threshold());
        let judged = match &entry.read {
            Ok(read) => self.asked(&scorer, (&entry.plugin, read)).await,
            Err(why) => Judged::from(Scored::Error(why.clone())),
        };
        (judged, threshold)
    }

    /// The scorer `plugin` names.
    fn scorer(&self, plugin: &PluginScoreRef) -> Result<ScorerPlugin, String> {
        let scoring = self.scoring.as_ref().ok_or("plugin scorers are not set up")?;
        scoring.plugins().get((&plugin.name, &plugin.plugin)).cloned()
    }

    /// What `scorer` makes of `read`: the verdict kept for the same params when its manifest
    /// caches, else, once the budget allows it, its answer, kept for the next run.
    async fn asked(&self, scorer: &ScorerPlugin, (plugin, read): (&PluginScoreRef, &Read)) -> Judged {
        let (of, config) = (self.of(scorer, read).await, self.config(scorer, read).await);
        let params = match request::params(scorer.decl(), (&of, &config)) {
            Ok(params) => params,
            Err(why) => return Judged::from(Scored::Error(format!("{why} (plugin {})", plugin.plugin))),
        };
        let key = scorer.decl().cache.then(|| recall::key(scorer, &params));
        if let Some(kept) = key.as_ref().and_then(|key| recalled(self.verdicts(), key)) {
            return Judged::from(kept);
        }
        if let Booking::Spent { reason, first } = self.booked().await {
            let refused = first.then(|| reason.clone());
            return Judged { scored: over_budget(unjudged(plugin, &reason)), refused };
        }
        let answered = self.called(scorer, params).await;
        if let Some(key) = &key {
            remember(self.verdicts(), key, (&answered, &self.redactor)).await;
        }
        Judged::from(answered)
    }

    /// `read`'s `of` as `scorer` is sent it: by the rules too unless its plugin is granted
    /// `redacted: false`, and media data never.
    async fn of(&self, scorer: &ScorerPlugin, read: &Read) -> Value {
        if scorer.is_redacted() && !is_data(scorer.decl().of, &read.of) {
            self.redactor.masked(read.of.clone()).await
        } else {
            read.of.clone()
        }
    }

    /// `read`'s keys as `scorer` is sent them: by the rules too unless its plugin is granted
    /// `redacted: false`.
    async fn config(&self, scorer: &ScorerPlugin, read: &Read) -> Map<String, Value> {
        if !scorer.is_redacted() {
            return read.config.clone();
        }
        let Value::Object(config) = self.redactor.masked(Value::Object(read.config.clone())).await else {
            return Map::new();
        };
        config
    }

    /// `scorer`'s answer to `params`, holding a permit of its plugin's limit; a failure is
    /// `error` with its code (D1404).
    async fn called(&self, scorer: &ScorerPlugin, params: Value) -> Scored {
        let (host, decl) = (scorer.host(), scorer.decl());
        let id = &host.manifest().id;
        let Some(permit) = self.limits.permit(id).await else {
            return Scored::Error(format!("{}: the per-host limiter has stopped (plugin {id})", Code::V5118));
        };
        let started = Instant::now();
        let answer = host.call(METHOD, params, decl.timeout).await;
        drop(permit);
        let result = match answer {
            Ok(result) => result,
            Err(error) => return Scored::Error(format!("{}: {error} (plugin {id})", error.code())),
        };
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let by = Answerer { plugin: id, version: &host.manifest().version, scorer: &decl.name, ms };
        let (judged, cost) = scored(&by, &result);
        if let (Some(budget), Some(cost)) = (self.scoring.as_ref().and_then(ModelScoring::budget), cost) {
            budget.spend(usd_picodollars(cost).unwrap_or(u64::MAX));
        }
        judged
    }

    /// No calls booked on the run's budget, refused only once its cost is spent (D1409);
    /// booked when calls are not counted.
    async fn booked(&self) -> Booking {
        match self.scoring.as_ref().and_then(ModelScoring::budget) {
            Some(budget) => budget.book(0).await,
            None => Booking::Booked,
        }
    }

    /// The run's verdict cache; `None` when it keeps none.
    fn verdicts(&self) -> Option<&dyn VerdictStore> {
        self.scoring.as_ref().and_then(ModelScoring::verdicts)
    }
}

/// An `unknown` that asked no plugin, for `reason` (D1409, D1410).
fn unjudged(plugin: &PluginScoreRef, reason: &str) -> Scored {
    let raw = json!({"plugin": {"id": plugin.plugin, "scorer": plugin.name, "categories": [], "cached": false}});
    Scored::Unknown { reason: format!("unknown: {reason} (plugin {})", plugin.plugin), raw }
}

#[cfg(test)]
#[path = "drive_tests.rs"]
pub(super) mod tests;
