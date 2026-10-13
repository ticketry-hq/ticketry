//! Retain interrupted attempts independently of the three-attempt failure budget.
pub const RECOVERY_MIGRATION_ID: &str = "0069_stage_pipeline_merge_recovery";

pub(super) const SQL: &str = "
CREATE TEMP TABLE ticketry_merge_turns_recovery_backup AS SELECT * FROM merge_turns;
CREATE TABLE stage_pipeline_step_attempts_recovery (
 id TEXT PRIMARY KEY NOT NULL, pipeline_run_id TEXT NOT NULL REFERENCES stage_pipeline_runs(id) ON DELETE CASCADE,
 step_id TEXT NOT NULL, step_index INTEGER NOT NULL, attempt_number INTEGER NOT NULL CHECK(attempt_number BETWEEN 1 AND 3),
 step_kind TEXT NOT NULL CHECK(step_kind IN ('agent','shell','merge')), purpose TEXT NOT NULL,
 status TEXT NOT NULL, agent_run_id TEXT NULL, delivery_marker TEXT NULL, exit_code INTEGER NULL,
 full_log_path TEXT NULL, agent_summary TEXT NULL, output TEXT NULL, failure_reason TEXT NULL,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 merge_phase TEXT NULL CHECK(merge_phase IN ('waiting_for_turn','blocked_on_base','rebasing','verifying','checking','integrating','integrated')),
 requested_at TEXT NULL, base_tip TEXT NULL, integrated_range TEXT NULL
);
INSERT INTO stage_pipeline_step_attempts_recovery SELECT * FROM stage_pipeline_step_attempts;
DROP TABLE merge_turns;
DROP TABLE stage_pipeline_step_attempts;
ALTER TABLE stage_pipeline_step_attempts_recovery RENAME TO stage_pipeline_step_attempts;
CREATE INDEX stage_pipeline_step_attempts_current ON stage_pipeline_step_attempts(pipeline_run_id,step_index,created_at,id);
CREATE TABLE merge_turns (
 id TEXT PRIMARY KEY NOT NULL, module_id TEXT NOT NULL, issue_id TEXT NOT NULL,
 worktree_id TEXT NOT NULL, agent_run_id TEXT NOT NULL,
 step_attempt_id TEXT UNIQUE NOT NULL REFERENCES stage_pipeline_step_attempts(id) ON DELETE CASCADE,
 requested_at TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('waiting','holding')),
 acquired_at TEXT NULL, lease_expires_at TEXT NULL,
 CHECK ((status='waiting' AND acquired_at IS NULL AND lease_expires_at IS NULL) OR
        (status='holding' AND acquired_at IS NOT NULL AND lease_expires_at IS NOT NULL))
);
INSERT INTO merge_turns SELECT * FROM ticketry_merge_turns_recovery_backup;
DROP TABLE ticketry_merge_turns_recovery_backup;
CREATE UNIQUE INDEX merge_turns_module_holder ON merge_turns(module_id) WHERE status='holding';
CREATE INDEX merge_turns_fifo ON merge_turns(module_id,requested_at,id);";
