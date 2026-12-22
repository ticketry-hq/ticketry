//! `t3_delegations`: one row per subtask a ticket Chat parent delegated
//! through T3 (CDN-4087).
//!
//! The row is written before the `delegated_task.request` is sent, holding
//! the command id and the whole payload, so a lost reply is resent byte for
//! byte under the same id and never as a second delegation. The parent run
//! and its caller's request id name one row; the child run id is minted with
//! it and its Agent Run appears only when the child thread is verified
//! (`bound`). A `reserved` or `dispatched` row holds its subtask: no second
//! delegation to it may start. Like the other chat journals, the chat-journal
//! installation step owns it, not the Runs ownership manifest.

pub(crate) const T3_DELEGATIONS_DDL: &str = "
CREATE TABLE IF NOT EXISTS t3_delegations (
    command_id TEXT PRIMARY KEY NOT NULL,
    parent_agent_run_id TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    client_request_id TEXT NOT NULL,
    input_digest TEXT NOT NULL,
    target_issue_id TEXT NOT NULL,
    child_agent_run_id TEXT NOT NULL UNIQUE,
    child_effect_id TEXT NOT NULL UNIQUE,
    environment_id TEXT NOT NULL,
    parent_thread_id TEXT NOT NULL,
    parent_t3_run_id TEXT NOT NULL,
    parent_node_id TEXT NOT NULL,
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    state TEXT NOT NULL DEFAULT 'reserved'
        CHECK (state IN ('reserved', 'dispatched', 'bound', 'rejected', 'failed')),
    sequence INTEGER,
    delegated_task_id TEXT,
    child_thread_id TEXT,
    error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (parent_agent_run_id, client_request_id),
    CHECK ((state = 'bound') = (child_thread_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS t3_delegations_target_state
    ON t3_delegations (target_issue_id, state);
CREATE UNIQUE INDEX IF NOT EXISTS t3_delegations_child_thread
    ON t3_delegations (environment_id, child_thread_id)
    WHERE child_thread_id IS NOT NULL;
";
