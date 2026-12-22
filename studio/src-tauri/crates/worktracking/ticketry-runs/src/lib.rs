#![deny(private_bounds, private_interfaces)]

//! Durable Runs history and everything that writes to it.
//!
//! A Run is the record of one agent execution: what was launched, what the
//! provider reported while it worked, and how it settled. The implementation
//! is split into persistence, GraphQL, authority, and hook-spool modules, but
//! this root is the only public boundary.
//!
//! The explicit exports below are intentional seams: GraphQL registration is
//! consumed by the schema crate, hook-spool types are consumed by the desktop
//! runtime, and the persistence/test-support types are consumed by sibling
//! slices and integration tests. The implementation modules stay private so
//! those seams cannot grow by accident.

mod authority;
mod graphql;
mod hook_spool;
mod persistence;

pub use authority::{
    restrict_sprint_suggestion_run_in, AuthorizationFailure, RunAuthority, RunPrincipal,
};
pub use graphql::register_graphql;
pub use hook_spool::{
    ensure_hook_spool_directory, hook_spool_directory, DrainReport, HookDiagnostic,
    HookLifecycleSink, HookSpool, HookSpoolError, HookSpoolRuntime, DEFAULT_BATCH_SIZE,
    MAX_HOOK_BYTES,
};
pub use persistence::{
    complete_thread_settlement, due_thread_settlements, end_live_chat_for_settlement,
    record_chat_reopen_in, record_confirmed_chat_settlement_in, refuse_thread_settlement, remove_thread_settlement,
    reopen_chat_run_in, thread_settlement_is_current, ReopenChatCondition, ThreadSettlement,
};
pub use persistence::timestamp::{format as format_timestamp, normalize as normalize_timestamp};
pub use persistence::{
    adopt, apply_delegated_effect_in, chat_prompt_sent_since, close_chat_run, end_chat_run, ensure_adopted,
    install_chat_journal_schema, keyed_dispatch_state, open_status_stream, outbox_adopted,
    owned_run_tables, preflight, publish_readiness, published_readiness_is_complete,
    readiness_open, readiness_unavailable, record_chat_cleanup_in, record_first_mcp_handshake,
    record_run_ended, record_sweep_ended, register_status_graphql, run_holding_in,
    terminating_signal, unavailable_error, work_item_id_forms, AdoptionEvidence, AgentRunHolding,
    AgentRunRecord, AttemptFailure, AttemptOutcome, AttemptService, AutomationAttemptProjection,
    AutomationAttemptRecord, ChatRunEnd, ClaimedLaunch, CleanupProgress, CompactionOutcome,
    CompactionPolicy, CompactionSchedule, CompatibilityService, DeliveryMode, DjangoGeneration,
    EffectService, EndOfLifeOrigin, EndedLaunch, LaunchDispatchService, LaunchEffectRecord,
    LaunchExecutor, LaunchExecutorFailure, LaunchIntent, LaunchOutcome,
    LaunchPreparationParticipant, LaunchReconciliationService, LaunchRuntimeEvidence,
    LaunchRuntimeProbe, LaunchSettlementParticipant, LifecycleAcceptance, LifecycleFact,
    LifecycleService, NewStatusEvent, OutboxService, ParticipantPair, PrepareLaunchRequest,
    PreparedLaunch, QueryProjectionService, ReconciledEffect, ReconciliationDecision,
    ReconciliationReport, RecordedLaunch, RunHostKind, RunSnapshot, RunStatusCaughtUp,
    RunStatusEvent, RunStatusFailed, RunStatusFrame, RunStatusResetRequired, RunStatusSnapshot,
    RunsPersistenceError, RunsPersistenceErrorCode, RunsReadinessGate, RunsServices,
    RuntimeIdentity, RuntimeObservation, Slice3Readiness, SourceClassification,
    StatusCompactionService, StatusEventPayload, StatusEventRecord, StatusEventRepository,
    StatusStreamRequest, StatusStreamService, TerminalAcceptance, TerminalFact, TerminalOutcome,
    TransitionOccurrence, ADOPTED_TABLES, ATTEMPT_COLUMNS, AUTHORED_TABLES, COMPACTION_BATCH,
    COMPACTION_INTERVAL, CURRENT_DJANGO_LEAF, DJANGO_COMPATIBILITY_PORTS, DJANGO_OWNER_ENV,
    MAX_LEASE_SECONDS, MAX_RECONCILIATION_BATCH, MAX_REPLAY_BYTES, MAX_REPLAY_EVENTS,
    READINESS_FILE, RETAINED_EVENTS, RETENTION_DAYS, RUNTIME_CONFLICT_CODE,
    RUN_OWNED_AUTHORED_TABLES, SUPPORTED_PAYLOAD_VERSION, VERSION,
};

pub use persistence::{
    STATUS_CURSOR_AHEAD_OF_SERVER, STATUS_CURSOR_COMPACTED, STATUS_EVENT_VERSION_INCOMPATIBLE,
    STATUS_EVENT_VERSION_UNSUPPORTED, STATUS_REPLAY_BOUNDED, STATUS_STREAM_BAD_REQUEST,
    STATUS_STREAM_UNAVAILABLE,
};
