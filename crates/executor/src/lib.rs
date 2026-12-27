//! Runs a Plan through the interfaces: frames, lifecycle, events and the redactor.
//!
//! The run, file and instance frames are pure state machines ([`RunOrchestrator`],
//! [`FileOrchestrator`], [`InstanceWorkflow`]). [`Executor`] runs a plan with one task per frame
//! that owns its machine and carries out its commands; workers report back as inputs. Shared
//! lifecycle results land in write-once [`SharedSlots`], events go out on the [`EventBus`] and
//! each action kind runs through the [`ActionExecutors`] registry.
//!
//! So far: the request pipeline (D141), `tower` services around the [`vc_interfaces::Transport`]
//! built by [`pipeline`]: timing, retry ([`HttpRetryPolicy`], D143), auth (a [`RequestStage`] null
//! object until M3), each api's `beforeRequest` hooks, the per-host limit ([`HostLimits`]) and the
//! per-attempt timeout. Hooks, custom checks and `script:` actions ([`ScriptExecutor`]) run
//! through the [`vc_interfaces::HookRunner`] in [`PipelineParts::hook_runner`] (D172). Runtime values: [`RunValues`] holds the var definitions of each level with
//! the active profiles applied once per run; each action reads its [`Frame`] and renders through
//! a renderer, so a `call:` sends the real request and saves values for later actions.
//! [`SeededRandom`] is the run's `--seed` random source, the same in every composition root.
//! [`Iterations`] is the seam the load engine drives: one test instance at a time, per user;
//! [`ProgramIterations`] runs the program's tests through it, the shared lifecycle once.

mod action;
mod ai;
mod ask;
mod bus;
mod cancel;
mod check;
mod error;
mod exchange_mask;
mod exit;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod grpc_fixture;
mod iterations;
#[cfg(test)]
mod loop_fixture;
mod machine;
mod mask;
mod pairing;
mod pipeline;
mod redactor;
mod score;
mod score_mask;
mod seeded;
mod shell;
mod slots;
mod summary;
mod summary_mask;
mod transcript_mask;
mod values;

pub use action::{
    ActionCx, ActionExecutor, ActionExecutors, ActionKindTag, ActionRequest, AuthKey, CacheEvent, CachedExecutor,
    CallExecutor, CleanupSink, ClientCerts, CommandExecutor, CommandShell, Descriptors, DescriptorsAt, InlineExecutor,
    Lease, LiveEnd, LiveRead, LiveStream, NoAuth, ProbedAuth, ProtocolRuntimes, ReflectedAt, RuleHooks, RunCache,
    ScriptExecutor, TestExecutor, TokenCache, auth_steps, body_actions, chosen_auth, probe_auth, probe_origin,
    reflected_descriptors,
};
use action::{CleanupCollector, Nested, called, own_limit};
pub use ai::{
    AiAnswer, AiFormat, AiFormatFactory, AiFormats, AiMark, AiMismatch, AiStats, AiStreamed, AiToolCall, AiTurns,
    AiUsage, FormatPlugin, PluginFormats, TokenLogprob, ToolReply, TurnReply, usd, usd_text,
};
pub use ask::Desk;
pub use bus::EventBus;
pub use cancel::CancelTree;
pub use error::ExecutorError;

pub use check::{Arguments, Judge, LiteralArgs, MatcherFn, MatcherRegistry, Schemas};
pub use exit::{EXIT_CANCELLED, EXIT_FAILED, EXIT_NOTHING_RAN, EXIT_PASSED, exit_code};
pub use iterations::{IterationCall, IterationFailure, IterationReport, Iterations};
pub use machine::{
    ActionReport, CANCELLED, ExchangeNote, FailedActions, FileCommand, FileEnd, FileInput, FileOrchestrator, FilePhase,
    InstanceCommand, InstanceInput, InstancePhase, InstanceScript, InstanceWorkflow, Launch, LoopReport,
    PendingCleanup, RunCommand, RunInput, RunOrchestrator, RunPhase, RunSummary, Saved, Stopper, Verdict,
};
pub use mask::{CelRule, MaskRule, MaskRuleMaker, MaskRules, RedactRuleKind, RegexRule};
pub use pipeline::{
    Attempted, BoxFuture, Call, Delivery, HasHead, Hop, HostLimit, HostLimits, HttpRetryPolicy, Jittered, NoRetry,
    OpenStream, Opening, Pipeline, PipelineParts, RequestStage, Retried, Retry, RetryOn, RetryPolicy, Stage,
    StreamPipeline, Timeout, Timing, Transmit, Unchanged, pipeline, stream_pipeline,
};
pub use redactor::{MASKED, RedactingSink, Redactor};
pub use score::{
    Asks, Budget, ModelInput, ModelScorer, ModelScorers, ModelScoring, PluginScorers, ScoreInput, Scored, Scorer,
    ScorerPlugin, Scorers,
};
pub use seeded::{MAX_FRESH_SEED, SeededRandom};
pub use shell::{Executor, IterationSetup, ProgramIterations, RunHandle, RunInterrupter, RunOptions};
pub use slots::{SharedResult, SharedSlots};
pub use summary::{
    CallSample, InstanceEnd, InstanceSamples, LabelSample, Sampled, Slot, SummaryJob, TestRuns, nearest_ranks,
};
use values::{Around, Render};
pub use values::{
    BodyFiles, Defined, ExampleRows, Frame, Iteration, RandomFor, RunInputs, RunValues, Unread, UnreadVar, config_text,
    draw_rows, example_rows, row_names, row_seed, unread_var,
};
