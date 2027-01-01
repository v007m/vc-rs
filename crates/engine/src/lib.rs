//! Engine facade and composition root: the only crate apps import.
//!
//! [`EngineBuilder`] is the one place that names the concrete adapters; apps get an
//! [`Engine`] and call it. So far the engine checks a project ([`Engine::check`]), plans and
//! runs its tests ([`Engine::plan`], [`Engine::run`]), lists its definitions
//! ([`Engine::list`]), explains a test, api or setting ([`Engine::explain`],
//! [`Engine::config_explain`]), lists and clears the cross-run cache ([`Engine::cache_list`],
//! [`Engine::cache_clear`]), exports the editor schemas ([`Engine::schema_export`]) and works out
//! guarded authoring changes and writes them ([`Engine::fix`], [`Engine::skip`],
//! [`Engine::unskip`], [`Engine::rename`], [`Engine::new_api`], [`Engine::new_api_from_curl`],
//! [`Engine::new_test`], [`Engine::new_auth`], [`Engine::new_file`], [`Engine::fmt`], [`Engine::init`],
//! [`Engine::save_call_as_test`], [`Engine::write`]), opens and saves the web UI editor's files
//! ([`Engine::read_file`], [`Engine::save_file`]), describes the project and its effective
//! settings, masked, whether its secrets resolve and what an auth's credentials are called
//! ([`Engine::project_info`], [`Engine::config_values`], [`Engine::check_secrets`],
//! [`Engine::test_auth`]), lists what tests and documents each api ([`Engine::coverage`]), and
//! imports specs and keeps api files in step with them ([`Engine::import`], [`Engine::sync`]).
//! Agent calls pass the profiles' agent policy and, when it asks, the approval queue
//! ([`Engine::policy_check`], [`Engine::admit`],
//! [`Engine::approvals_list`], [`Engine::approvals_decide`]); an agent's `vc call`, run and
//! definition write are gated so ([`Engine::write_definition`]).
//! A load scenario runs its stages and judges its thresholds ([`Engine::load`]). A mock
//! serves the project's apis on a local port ([`Engine::mock`]). Plugins are
//! fetched, approved and removed ([`Engine::plugin_fetch`], [`Engine::plugin_approve`],
//! [`Engine::plugin_list`], [`Engine::plugin_remove`]). The model and
//! diagnostics types apps need are re-exported here (D108).
//!
//! ```
//! use vc_engine::Engine;
//!
//! let schemas = Engine::schema_export().unwrap();
//! assert_eq!(schemas[0].file_name, "config.schema.json");
//! ```

mod adhoc;
mod agent_gate;
mod agent_usage;
mod agent_write;
mod alert_preview;
mod alert_samples;
mod alerts;
mod approvals;
mod authoring;
mod body_files;
mod body_shape;
mod build_map;
mod builder;
mod builder_ports;
mod builder_scratchpad;
mod by_tag;
mod cache;
mod call;
mod call_draft;
mod call_report;
mod callbacks;
mod capture;
mod check;
mod check_alerts;
mod check_mocks;
mod check_plugins;
mod check_profiles;
mod check_schedules;
mod check_secrets;
mod check_tls;
mod client_certs;
mod client_out;
mod compare;
mod compilation;
mod complete;
mod config_explain;
mod config_tree;
mod config_values;
mod coverage;
mod create;
mod create_api;
mod create_auth;
mod create_curl;
mod create_load;
mod create_vars;
mod curl;
mod edit;
mod edit_pointers;
mod editor_files;
mod editor_help;
mod engine;
mod env_findings;
mod error;
mod examples;
mod explain;
mod failed;
mod fetch;
mod file_refs;
mod fix;
mod fix_json;
mod fix_settle;
mod format;
mod history;
mod import;
mod import_dataset;
mod import_graphql;
mod import_grpc;
mod import_homes;
mod import_recorded;
#[cfg(test)]
mod import_sample;
mod import_scratchpad;
mod import_shown;
mod import_titles;
mod import_write;
mod init;
mod init_client;
mod interrupt;
mod list;
mod list_detail;
mod live_call;
mod load;
mod load_ai;
mod load_findings;
mod load_gauges;
mod load_limit;
mod load_live;
mod load_report;
mod load_scores;
mod load_test_report;
mod load_warnings;
mod login_env;
mod migrate;
mod mock;
mod mock_answer;
mod mock_check;
mod mock_faults;
#[cfg(test)]
mod mock_fixture;
mod mock_handler;
mod mock_record;
mod mock_reply;
mod mock_routes;
mod mock_setup;
mod mock_spec;
mod mock_store;
mod mock_values;
mod notify;
mod paths;
mod plan;
mod plugin_client;
mod plugin_format_hosts;
mod plugin_formats;
mod plugin_hosts;
mod plugin_intact;
mod plugin_lock;
mod plugin_lock_view;
mod plugin_manifest;
mod plugin_manifest_formats;
mod plugin_manifest_scorers;
mod plugin_manifest_types;
mod plugin_scorers;
mod plugin_scoring;
mod plugin_state;
mod plugin_types;
mod plugins;
mod policy;
mod ports;
mod project;
mod project_info;
mod releases;
mod rename;
mod rename_name;
mod reporting;
mod request;
mod restricted;
mod run;
mod run_feed;
mod run_pump;
#[cfg(test)]
mod sample;
mod save_call;
mod schedule_export;
mod schedule_put;
mod schedules;
mod schema;
mod scratchpad_secrets;
mod sdk_export;
mod sdk_generate;
mod sdk_generate_go;
mod sdk_generate_py;
mod sdk_generate_ts;
mod sdk_paths;
mod secured;
mod selection;
mod settings;
mod shown;
mod skip;
mod snapshot_guard;
mod spec_headers;
mod staged;
mod steady;
mod stored;
mod stored_parts;
mod suite;
mod sync;
mod sync_apply;
mod sync_plan;
mod sync_rules;
mod sync_snapshot;
mod test_auth;
mod test_history;
mod tool_policy;
mod uncovering;
mod uncovering_items;
mod user;
mod user_settings;
mod user_settings_text;
mod var_shadow;
mod vcs_pane;
mod wanted;
mod watch;
mod yaml_out;

pub use agent_usage::{AgentTotals, AgentUsage, MAX_USAGE_DAYS, ToolUsage, USAGE_DAYS, UsageCount};
pub use agent_write::WriteRequest;
pub use alert_preview::AlertPreview;
pub use alert_samples::AlertSent;
pub use approvals::{APPROVAL_WAIT, Admission, AgentOutcome};
pub use body_shape::{Retyped, ShapeChange};
pub use builder::EngineBuilder;
pub use cache::{CacheCleared, CacheReport};
pub use call_draft::{CallDraft, WrittenNode};
pub use call_report::{CallReport, SavedValue};
pub use callbacks::{CallbackAnswer, CallbackCall, CallbackError, CallbackInbox, Callbacks};
pub use capture::Capture;
pub use check::{CheckReport, CheckRequest};
pub use check_secrets::{SecretCheck, SecretsChecked};
pub use compare::{RunComparison, SLOWER, TestChange, compare_tests};
pub use compilation::{Compilation, CompiledProgram};
pub use complete::CompleteKind;
pub use config_values::{ConfigLayer, ConfigValue, ConfigValues};
pub use coverage::{Coverage, CoveredApi};
pub use create::{Added, NewTest};
pub use create_api::NewApi;
pub use create_auth::{NewAuth, auth_fields};
pub use curl::curl_of;
pub use edit::{Changes, FileChange};
pub use edit_pointers::{EditOp, EditedFile, PointerEdit, PointerEdits};
pub use editor_files::{OpenedFile, SaveFile, SavedFile};
pub use editor_help::{Completion, CompletionKind, EditorRequest, Hover, hover_at};
pub use engine::Engine;
pub use error::EngineError;
pub use explain::{ApiExplained, AuthShown, ExplainReport, SentHeader};
pub use file_refs::{FileReference, FileReferences};
pub use fix::{FixReport, NotApplied};
pub use import::{ImportRequest, Keep};
pub use init::INIT_FOLDERS;
pub use init_client::{InitChange, InitChoices};
pub use interrupt::{Interrupter, Interrupts, interrupts};
pub use list::{ListReport, Listed};
pub use list_detail::{ApiCall, action_call};
pub use live_call::{LiveEvent, LiveIo, LiveSend};
pub use load_ai::LoadAi;
pub use load_report::{ErrorKind, LoadBreach, LoadEnding, LoadReport, LoadRequest, LoadWatch};
pub use load_scores::LoadScore;
pub use load_test_report::LoadTestReport;
pub use mock::{MOCK_PORT, MockHit, MockRequest, MockRoute, MockServer};
pub use paths::under;
pub use plan::PlanReport;
pub use plugin_client::PluginChange;
pub use plugin_hosts::launch_plugin;
pub use plugins::{PluginListing, PluginOffer, PluginState};
pub use policy::{AgentCall, Permission};
pub use project_info::ProjectInfo;
pub use request::{
    AdhocCall, CallRequest, ExplainRequest, ListKind, ListRequest, PlanRequest, ReportFlags, RunRequest, SelectRequest,
};
pub use run::RunReport;
pub use run_feed::{RunFeed, RunWatch};
pub use save_call::CallAsTest;
pub use schedule_export::ScheduleExport;
pub use schedules::{DueSchedule, NotifyChannel, ScheduleEdit, ScheduleListing, ScheduleSpec};
pub use schema::SchemaFile;
pub use scratchpad_secrets::{ScratchSecret, SecretsRemoved};
pub use sdk_export::{Export, RunnerOnly};
pub use sdk_generate::{GeneratedCode, SdkGenerateRequest, SdkLang};
pub use settings::setting_keys;
pub use skip::SkipRequest;
pub use stored::{HistoryReport, ReportFiles, ReportRequest, StoredRun, instance_label, started};
pub use stored_parts::{StoredConversation, StoredFailure, StoredSummary};
pub use suite::NewSuite;
pub use sync::{SyncMode, SyncReport, SyncRequest};
pub use sync_plan::SyncSide;
pub use test_auth::{AuthTested, TestAuthRequest};
pub use test_history::{MOST_RUNS, TestResults};
pub use user_settings::{NEW_FILE, UserSetting, UserSettingEdit, UserSettings, UserSettingsChange};
pub use vc_diagnostics::{
    Code, Diagnostic, Diagnostics, DiagnosticsError, Fix, JsonRenderer, Label, Render, Severity, Summary, TextRenderer,
    coded_line,
};
pub use vc_interfaces::{
    AgentAction, ApiTrend, Approval, ApprovalId, ApprovalRequest, ApprovalStatus, CheckRow, DatasetOptions, Decided,
    ExchangeRow, LoggedAction, PluginKind, PluginManifest, PluginPermissions, PluginStderr, RunFilter, RunId, RunRow,
    RunStart, ScoreRow, TestRow, TestTrend, VcsChange, VcsCommit, VcsFile, VcsStatus, Verdict,
};
pub use vc_model::{
    ActionId, Bodies, CellSummary, CheckKind, CheckResult, CleanupRecord, Effect, EntrySummary, Event, Exchange,
    Failure, FileKind, Gate, GateVerdict, GridRow, HostStats, InstanceId, Judged, Location, Method, MetricSummary,
    Names, Origin, OwnerKey, Planned, Reducer, RunStatus, SampleCounts, ScheduleRunner, Score, Sequenced, SourceFileId,
    SourceFiles, SourcePath, SourceSpan, Speaker, Stat, Stopped, SummaryGrid, SummaryMetric, SummaryPart,
    SummaryResult, SummaryScope, SummaryStatus, TagRollup, TagRow, TestResult, TestStatus, ToolKind, ToolRecord,
    Totals, Transcript, TranscriptRow, TranscriptRows, TranscriptTurn, UserLine, UserSpend, check_detail, check_label,
    check_parts, cut_body, summary_grid,
};
