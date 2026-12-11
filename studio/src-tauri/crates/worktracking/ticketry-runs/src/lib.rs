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

mod board_chat_move;
mod board_launch_receipt;
mod board_presence;
mod board_received_state_move;
pub use board_received_state_move::{
    install as install_board_received_state_moves, prune as prune_board_received_state_moves,
    received_into_groups as board_received_state_moves_into_groups,
    record_in as record_board_received_state_move_in, BoardReceivedStateMove,
    MIGRATION_ID as BOARD_RECEIVED_STATE_MOVES_MIGRATION_ID,
};
pub use board_chat_move::{
    board_chat_move_receipt, finish_source_board_chat_move,
    install as install_board_chat_move_receipts, prepare_board_chat_continuation,
    publish_board_chat_continuation, refuse_fresh_board_chat_move_before_launch,
    settle_fresh_board_chat_move, BoardChatMove,
    BoardChatMoveEndpoint, FreshBoardChatMove, FreshBoardChatMoveState,
    AUTHORITY_MIGRATION_ID as BOARD_CHAT_MOVE_AUTHORITY_MIGRATION_ID,
    MIGRATION_ID as BOARD_CHAT_MOVE_RECEIPTS_MIGRATION_ID,
    REFUSAL_MIGRATION_ID as BOARD_CHAT_MOVE_REFUSAL_MIGRATION_ID,
};
pub use board_presence::{
    board_chat_route, board_peer_launch_status, board_workflow_runs,
    install as install_board_run_presence,
    install_peer_consent as install_board_peer_launch_consent, mark_board_run_reachability_in,
    publish_board_run_in, remote_workflow_mac, BoardChatRoute, BoardPeerLaunchStatus,
    BoardWorkflowRun, MIGRATION_ID as BOARD_RUN_PRESENCE_MIGRATION_ID,
    PEER_CONSENT_MIGRATION_ID as BOARD_PEER_LAUNCH_CONSENT_MIGRATION_ID,
};

pub use authority::{
    restrict_sprint_suggestion_run_in, AuthorizationFailure, RunAuthority, RunPrincipal,
};
pub use graphql::register_graphql;
pub use hook_spool::{
    ensure_hook_spool_directory, hook_spool_directory, DrainReport, HookDiagnostic,
    HookLifecycleSink, HookSpool, HookSpoolError, HookSpoolRuntime, DEFAULT_BATCH_SIZE,
    MAX_HOOK_BYTES,
};
pub use persistence::timestamp::{format as format_timestamp, normalize as normalize_timestamp};
pub use persistence::{
    adopt, chat_cleanup_state, close_chat_run, end_chat_run, ensure_adopted,
    install_chat_journal_schema, keyed_dispatch_state, open_status_stream, outbox_adopted,
    owned_run_tables, preflight, publish_readiness, published_readiness_is_complete,
    readiness_open, readiness_unavailable, record_chat_cleanup_in, record_first_mcp_handshake,
    record_run_ended, record_sweep_ended, register_status_graphql, run_holding_in,
    terminating_signal, unavailable_error, work_item_id_forms, AdoptionEvidence, AgentRunHolding,
    AgentRunRecord, AttemptFailure, AttemptOutcome, AttemptService, AutomationAttemptProjection,
    AutomationAttemptRecord, BoardRunLocation, ChatRunEnd, ClaimedLaunch, CleanupProgress,
    CompactionOutcome, CompactionPolicy, CompactionSchedule, CompatibilityService, DeliveryMode,
    DjangoGeneration, EffectService, EndOfLifeOrigin, EndedLaunch, LaunchDispatchService,
    LaunchEffectRecord, LaunchExecutor, LaunchExecutorFailure, LaunchIntent, LaunchOutcome,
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
    has_live_workflow_run, live_workflow_runs, workflow_run_ids, workflow_runs, RunRequester,
};

pub use persistence::{
    STATUS_CURSOR_AHEAD_OF_SERVER, STATUS_CURSOR_COMPACTED, STATUS_EVENT_VERSION_INCOMPATIBLE,
    STATUS_EVENT_VERSION_UNSUPPORTED, STATUS_REPLAY_BOUNDED, STATUS_STREAM_BAD_REQUEST,
    STATUS_STREAM_UNAVAILABLE,
};

pub use board_launch_receipt::{
    find as board_launch_receipt, insert as record_board_launch_receipt,
    install as install_board_launch_receipts, installed as board_launch_receipts_installed,
    start_refusal as board_launch_start_refusal, BoardLaunchReceipt, BoardLaunchStartRefusal,
    MIGRATION_ID as BOARD_LAUNCH_RECEIPTS_MIGRATION_ID,
};
