//! Migration-safe persistence boundary for durable Runs history.
//!
//! `RunsServices` is installed in the live GraphQL schema, so Agent Run
//! holdings and lifecycle ingress are authoritative Rust paths. Run-scoped
//! termination is owned by `terminal_cleanup`, while Runs supplies the Agent
//! Run outcome and durable status transaction used at settlement. Launches
//! reach their executor as a `LaunchExecutor`, which
//! performs one already-durable effect and reports a typed outcome without
//! ever writing a Runs table. Effects that outlive a crash are drained by
//! reconciliation, which observes the deterministic runtime identity through a
//! read-only `LaunchRuntimeProbe` before it adopts, executes, fails, or keeps
//! cleaning up. Callers may open only explicitly supplied databases.

mod adoption;
mod attempt_commands;
mod attempt_delivery;
mod attempt_queries;
mod chat_journal_schema;
mod chat_launch_withdrawal;
mod chat_prompt_sent;
mod chat_run_close;
mod chat_run_end;
mod chat_run_reopen;
mod thread_settlement;
mod watched_chat_settlement;
use ticketry_entities as entities;
mod delegated_launch;
mod delegation_journal_schema;
mod delivery_mode;
mod end_of_life;
mod error;
mod intent;
mod keyed_dispatch;
mod launch_claim;
mod launch_cleanup;
mod launch_defer;
mod launch_dispatch;
mod launch_end_settlement;
mod launch_executor;
mod launch_outcome;
mod launch_preparation;
mod launch_probe;
mod launch_reconciliation;
mod launch_scan;
mod launch_unstarted_failure;
mod lifecycle;
mod live_chat_settlement;
mod lifecycle_types;
mod mcp_handshake;
mod ownership_manifest;
mod participant_pair;
mod queries;
mod readiness;
mod readiness_gate;
mod records;
mod repositories;
mod run_host_kind;
mod run_host_reconciliation;
mod runtime_directory;
mod schema;
mod services;
mod stage_skill_availability;
mod status_compaction;
mod status_compaction_schedule;
mod status_frames;
mod status_stream;
mod status_subscription;
mod status_wakeup;
pub(crate) mod timestamp;
mod work_item_scope;

pub use adoption::{
    adopt, ensure_adopted, outbox_adopted, preflight, AdoptionEvidence, DjangoGeneration,
    SourceClassification,
};
pub use chat_journal_schema::{install_chat_journal_schema, record_chat_cleanup_in};
pub use chat_prompt_sent::chat_prompt_sent_since;
pub use chat_run_close::close_chat_run;
pub use chat_run_end::{end_chat_run, ChatRunEnd};
pub use delegated_launch::apply_delegated_effect_in;
pub use chat_run_reopen::{record_chat_reopen_in, reopen_chat_run_in, ReopenChatCondition};
pub use delivery_mode::DeliveryMode;
pub use end_of_life::{record_run_ended, record_sweep_ended, terminating_signal, EndOfLifeOrigin};
pub use error::{RunsPersistenceError, RunsPersistenceErrorCode};
pub use intent::LaunchIntent;
pub use keyed_dispatch::keyed_dispatch_state;
pub use launch_claim::{ClaimedLaunch, MAX_LEASE_SECONDS};
pub use launch_cleanup::CleanupProgress;
pub use launch_dispatch::LaunchDispatchService;
pub use launch_end_settlement::EndedLaunch;
pub use launch_executor::{LaunchExecutor, LaunchExecutorFailure, LaunchRuntimeEvidence};
pub use launch_outcome::LaunchSettlementParticipant;
pub use launch_outcome::{LaunchOutcome, RecordedLaunch};
pub use launch_preparation::LaunchPreparationParticipant;
pub use launch_preparation::{PrepareLaunchRequest, PreparedLaunch, RunSnapshot};
pub use launch_probe::{LaunchRuntimeProbe, RuntimeIdentity, RuntimeObservation};
pub use launch_reconciliation::{
    LaunchReconciliationService, ReconciledEffect, ReconciliationDecision, ReconciliationReport,
    MAX_RECONCILIATION_BATCH, RUNTIME_CONFLICT_CODE,
};
pub use lifecycle_types::{
    LifecycleAcceptance, LifecycleFact, TerminalAcceptance, TerminalFact, TerminalOutcome,
};
pub use live_chat_settlement::end_live_chat_for_settlement;
pub use mcp_handshake::record_first_mcp_handshake;
pub use ownership_manifest::{
    owned_tables as owned_run_tables, ADOPTED_TABLES, ATTEMPT_COLUMNS,
    AUTHORED_TABLES as RUN_OWNED_AUTHORED_TABLES, DJANGO_COMPATIBILITY_PORTS, DJANGO_OWNER_ENV,
};
pub use participant_pair::ParticipantPair;
pub use queries::run_holding_in;
pub use readiness::{
    publish as publish_readiness, published_readiness_is_complete, unavailable_error,
    Slice3Readiness, READINESS_FILE,
};
pub use readiness_gate::RunsReadinessGate;
pub use records::{
    AgentRunHolding, AgentRunRecord, AttemptFailure, AttemptOutcome, AutomationAttemptProjection,
    AutomationAttemptRecord, LaunchEffectRecord, StatusEventRecord, TransitionOccurrence,
};
pub use repositories::{
    AgentRunRepository, AutomationAttemptRepository, CompactionWatermarkRepository,
    LaunchEffectRepository, NewStatusEvent, StatusEventRepository,
};
pub use run_host_kind::RunHostKind;
pub use schema::{AUTHORED_TABLES, CURRENT_DJANGO_LEAF, VERSION};
pub use services::{
    AttemptService, CompatibilityService, EffectService, LifecycleService, OutboxService,
    QueryProjectionService, RunsServices, StatusStreamService,
};
pub use status_compaction::{
    CompactionOutcome, CompactionPolicy, StatusCompactionService, COMPACTION_BATCH,
    RETAINED_EVENTS, RETENTION_DAYS,
};
pub use status_compaction_schedule::{CompactionSchedule, COMPACTION_INTERVAL};
pub use status_frames::{
    RunStatusCaughtUp, RunStatusEvent, RunStatusFailed, RunStatusFrame, RunStatusResetRequired,
    RunStatusSnapshot, StatusEventPayload, SUPPORTED_PAYLOAD_VERSION,
};
pub use status_stream::{StatusStreamRequest, MAX_REPLAY_BYTES, MAX_REPLAY_EVENTS};
pub use thread_settlement::{
    complete_thread_settlement, due_thread_settlements, refuse_thread_settlement,
    remove_thread_settlement, thread_settlement_is_current, ThreadSettlement,
};
pub use watched_chat_settlement::record_confirmed_chat_settlement_in;
pub use work_item_scope::work_item_id_forms;

pub fn register_status_graphql(builder: seaography::Builder) -> seaography::Builder {
    status_subscription::register(builder)
}

pub fn readiness_open(ctx: &seaography::async_graphql::Context<'_>) -> bool {
    readiness_gate::open(ctx)
}

pub fn readiness_unavailable() -> seaography::async_graphql::Error {
    readiness_gate::unavailable()
}

/// Open the project status stream directly. Tests and supported in-process
/// callers use this seam so the connection ordering is exercised without a
/// GraphQL document in the way.
pub fn open_status_stream(
    service: &StatusStreamService,
    request: StatusStreamRequest,
) -> impl futures_util::Stream<Item = RunStatusFrame> + Send + 'static {
    status_stream::open(service.clone(), request)
}

pub use status_frames::failure_code::{
    BAD_REQUEST as STATUS_STREAM_BAD_REQUEST, EVENT_VERSION as STATUS_EVENT_VERSION_UNSUPPORTED,
    UNAVAILABLE as STATUS_STREAM_UNAVAILABLE,
};
pub use status_frames::reset_reason::{
    AHEAD_OF_SERVER as STATUS_CURSOR_AHEAD_OF_SERVER, COMPACTED as STATUS_CURSOR_COMPACTED,
    EVENT_VERSION_INCOMPATIBLE as STATUS_EVENT_VERSION_INCOMPATIBLE,
    REPLAY_BOUNDED as STATUS_REPLAY_BOUNDED,
};
pub(crate) use status_frames::{failure_code, reset_reason};

mod merge_turn_release;
