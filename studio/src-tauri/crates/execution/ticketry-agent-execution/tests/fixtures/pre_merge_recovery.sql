-- Recorded schema before 0069; retained as an upgrade fixture.

CREATE TABLE stage_pipeline_runs (
 id TEXT PRIMARY KEY NOT NULL, decision_id TEXT UNIQUE NOT NULL,
 issue_id TEXT NOT NULL, issue_type_id TEXT NOT NULL, state_id TEXT NOT NULL,
 workflow_revision INTEGER NOT NULL, agent_run_id TEXT NULL, worktree_id TEXT NULL,
 checkout_path TEXT NOT NULL, launch_configuration TEXT NOT NULL CHECK(json_valid(launch_configuration)),
 pipeline_snapshot TEXT NOT NULL CHECK(json_valid(pipeline_snapshot)), status TEXT NOT NULL,
 current_step_index INTEGER NOT NULL DEFAULT 0, held_reason TEXT NULL,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX stage_pipeline_runs_issue ON stage_pipeline_runs(issue_id,status);
CREATE TABLE stage_pipeline_step_attempts (
 id TEXT PRIMARY KEY NOT NULL, pipeline_run_id TEXT NOT NULL REFERENCES stage_pipeline_runs(id) ON DELETE CASCADE,
 step_id TEXT NOT NULL, step_index INTEGER NOT NULL, attempt_number INTEGER NOT NULL CHECK(attempt_number BETWEEN 1 AND 3),
 step_kind TEXT NOT NULL CHECK(step_kind IN ('agent','shell','merge')), purpose TEXT NOT NULL,
 status TEXT NOT NULL, agent_run_id TEXT NULL, delivery_marker TEXT NULL, exit_code INTEGER NULL,
 full_log_path TEXT NULL, agent_summary TEXT NULL, output TEXT NULL, failure_reason TEXT NULL,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 UNIQUE(pipeline_run_id,step_index,attempt_number,purpose)
);
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN merge_phase TEXT NULL CHECK(merge_phase IN ('waiting_for_turn','rebasing','verifying','checking','integrating','integrated'));
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN requested_at TEXT NULL;
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN base_tip TEXT NULL;
ALTER TABLE stage_pipeline_step_attempts ADD COLUMN integrated_range TEXT NULL;
CREATE TABLE merge_turns (
 id TEXT PRIMARY KEY NOT NULL, module_id TEXT NOT NULL, issue_id TEXT NOT NULL,
 worktree_id TEXT NOT NULL, agent_run_id TEXT NOT NULL,
 step_attempt_id TEXT UNIQUE NOT NULL REFERENCES stage_pipeline_step_attempts(id) ON DELETE CASCADE,
 requested_at TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('waiting','holding')),
 acquired_at TEXT NULL, lease_expires_at TEXT NULL,
 CHECK ((status='waiting' AND acquired_at IS NULL AND lease_expires_at IS NULL) OR
        (status='holding' AND acquired_at IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE UNIQUE INDEX merge_turns_module_holder ON merge_turns(module_id) WHERE status='holding';
CREATE INDEX merge_turns_fifo ON merge_turns(module_id,requested_at,id);
CREATE TABLE ticketry_stage_pipeline_migrations (migration_id TEXT PRIMARY KEY NOT NULL);
INSERT INTO ticketry_stage_pipeline_migrations VALUES ('0067_stage_pipeline_runs'), ('0068_stage_pipeline_merge');
