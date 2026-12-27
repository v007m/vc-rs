//! IDs, spans, the compiled program, and the Plan and Event types: pure data.
//!
//! Text such as IDs and names is interned once in a [`StringTable`] and passed around as a
//! 4-byte [`Sym`]. Each kind of ID wraps a `Sym` (or an index) in its own newtype, so an
//! [`ApiId`] can never be used where a [`TestId`] is expected:
//!
//! ```compile_fail
//! # use vc_model::{ApiId, StringTable, TestId};
//! let mut table = StringTable::new();
//! let api = ApiId::new(table.intern("users#create").unwrap());
//! let test: TestId = api;
//! ```

mod agent_loop;
mod agents;
mod ai;
mod ai_budget;
mod ai_price;
mod alerts;
mod api;
mod asked;
mod body_file;
mod builder;
mod callback;
mod command;
mod config;
mod credential;
mod cron;
mod date;
mod defs;
mod effect;
mod error;
mod event;
mod exchange;
mod expect;
mod files;
mod form;
mod grpc;
mod history;
mod hooks;
mod host_pattern;
mod ids;
mod json_text;
mod labels;
mod matrix;
mod names;
mod outcome;
mod plan;
mod plugin_format;
mod plugin_score;
mod printable;
mod program;
mod protocol;
mod rubric;
mod schedule;
mod score;
mod secrets;
mod source;
mod span;
mod splitmix;
mod strings;
mod summary;
mod summary_grid;
mod summary_result;
mod tag_ns;
mod tag_rollup;
mod template;
mod template_reads;
mod test;
mod tls;
mod transcript;
mod transcript_text;
mod units;
mod verbs;

pub use agent_loop::{AgentLoop, LoopLimits, SimUser, Stopped, Tool, ToolCall, ToolKind, ToolSource, is_tool_name};
pub use agents::{Access, AgentPolicy, CallAccess};
pub use ai::{AiFormatName, AiPaths, AiSpec, ToolCallPaths, UsagePaths};
pub use ai_budget::{AiBudget, PoolBudget};
pub use ai_price::{Price, PriceTable, micros};
pub use alerts::{Alert, AlertChannel, AlertTrigger};
pub use api::{
    Api, ApiGroup, ApiSource, BodySpec, ExchangeItem, ExchangeKind, GraphqlBody, JsonrpcBody, PartSpec, PluginBody,
    StreamSettings,
};
pub use asked::AskedNote;
pub use body_file::{FILE_KEY, MULTIPART, basename, file_parts, file_path, is_multipart, part_pointer};
pub use builder::ProgramBuilder;
pub use callback::{CALLBACK_ELSEWHERE, CALLBACK_PREFIX, CALLBACK_WAIT, is_callback_id};
pub use command::{Background, CommandLine, CommandStep, Ready, escapes};
pub use config::{
    AUTH_NEEDS, AUTH_OWN_NEEDS, AuthDef, Config, Dataset, Defaults, GeneratorDef, HooksConfig, HttpRetry, LoadScenario,
    LoadStage, MixEntry, PluginRef, Profile, auth_needs, auth_own_needs,
};
pub use credential::credential;
pub use cron::Cron;
pub use date::Date;
pub use defs::{
    AllowFailure, AuthRef, CacheSpec, Examples, HookRef, Lifecycle, Loop, Method, Owner, Poll, RequestHooks, Retry,
    RunBlocks, SaveSpec, Skip, Tag, VarDefs,
};
pub use effect::Effect;
pub use error::ModelError;
pub use event::{Event, Feed, HostStats, Sequenced};
pub use exchange::{
    ConnectionInfo, Exchange, HttpResponse, HttpVersion, PLUGIN_SCHEME, RenderedRequest, StreamMessage, Timing,
    wire_host,
};
pub use expect::{Check, CheckKind, CheckResult, Expect, Matcher, MatcherArg, MatcherCall, Origin};
pub use files::SourceFiles;
pub use form::{form_pairs, form_text};
pub use grpc::{GrpcCall, RpcKind, grpc_code, grpc_code_name};
pub use history::{Bodies, DEFAULT_KEEP, DEFAULT_MAX_BODY, HistoryConfig, Keep, cut_body};
pub use hooks::{HookModule, HookModules, import_paths};
pub use host_pattern::{HostPattern, HostPatternError};
pub use ids::{ActionId, ApiId, AuthId, DatasetId, FileId, ProfileId, SourceFileId, TestId, TlsClientId, VarName};
pub use labels::{InstanceLabels, instance_marks};
pub use matrix::{MATRIX_CELLS, MATRIX_VARS, Matrix, scalar_text};
pub use names::{Location, Names, Planned, check_detail, check_label, check_label_of, check_parts};
pub use outcome::{ActionOutcome, CleanupRecord, Failure, OwnerKey, RunStatus, TestResult, TestStatus, Totals};
pub use plan::{Instance, InstanceId, Needs, Plan, PlannedAction, PlannedFile, PlannedSummary, SkippedTest};
pub use plugin_format::PluginFormatRef;
pub use plugin_score::{PluginScoreRef, PluginScorerOf};
pub use printable::{one_line, printable};
pub use program::Program;
pub use protocol::{AllowedKeys, PROTOCOL_KEYS, PROTOCOL_NEEDS, Protocol, ProtocolKeys, STREAM_SHAPES, StreamShape};
pub use rubric::{JudgeMode, ModelRef, Rubric, RubricExample, RubricId, RubricInput, RubricLabel, RubricOutput};
pub use schedule::{Schedule, ScheduleRunner};
pub use score::{Score, ScoreSpec, ScorerKeys, ScorerName, Verdict};
pub use secrets::{
    DEFAULT_SECRETS_PROVIDER, DEFAULT_SECRETS_SCHEMA, PROFILE_VARIABLE, RedactRule, SchemaNames, SecretsConfig,
    schema_names, secret_name,
};
pub use source::{
    BUILD_ROOTS, CONFIG_FILES, ContentHash, FileKind, SourceFile, SourcePath, YML_NOT_READ, build_mirror, hidden_part,
    resolve_path, yml_renamed,
};
pub use span::{Pos, SourceSpan};
pub use splitmix::{SPLITMIX_GAMMA, SplitMix, fnv1a, splitmix_mix};
pub use strings::{StringTable, Sym};
pub use summary::{Baseline, CiLevel, Distribution, GateUnit, Reducer, Summary, SummaryEntry, SummaryMetric};
pub use summary_grid::{GridRow, SummaryGrid, partial_text, stat_value, summary_grid};
pub use summary_result::{
    CellSummary, EntrySummary, Gate, GateVerdict, Judged, MetricSummary, SampleCounts, Stat, SummaryPart,
    SummaryResult, SummaryScope, SummaryStatus,
};
pub use tag_ns::{TAG_NAMESPACES, TagIds, TagNamespace, cell_tags, in_namespace, namespace_of, tag_link, tag_title};
pub use tag_rollup::{RunOutcome, TagRollup, TagRow, TaggedRun, tag_rollup, titled};
pub use template::{
    CelProgram, CelSource, Namespace, Part, Path, PipeCall, Reference, ScalarSource, ScalarStyle, Segment,
    StatusPattern, Template, TemplateValue,
};
pub use template_reads::template_reads;
pub use test::{Action, ActionKind, InlineRequest, Test, TestBody, TestFile};
pub use tls::{ClientCert, ClientMaterial, TlsClient, TlsConfig, inline_pem};
pub use transcript::{ToolRecord, Transcript, TranscriptTurn, UserLine, UserSpend};
pub use transcript_text::{
    SHOWN_TURNS, Speaker, TEXT_CHARS, TranscriptRow, TranscriptRows, duration_text, picodollars_usd, usd_text,
};
pub use units::{Duration, Size};
pub use verbs::{is_third_person, third_person};
