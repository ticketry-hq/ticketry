//! The terminal side of the live gate, scripted: a terminal agent runs from
//! its start to its verified kill, and each start and kill records what the
//! store said about the task's chat runs at that moment, so a case can show
//! the order the product kept.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_entities::{launch_material, session};
use ticketry_launch::TerminalLaunchError;
use ticketry_terminal::{
    CleanupKillResult, CleanupRuntimeObservation, PersistedSessionName, TerminalCleanupRuntime,
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalRuntimeObservation,
    VerifiedTerminalRuntime,
};

/// The task's chat facts when a terminal agent started or was killed.
#[derive(Clone, Debug)]
pub struct Moment {
    pub agent_run_id: String,
    /// Chat launch effects prepared and not yet applied.
    pub chat_prepared: i64,
    /// Chat launch commands T3 has answered (sent, not just journaled).
    pub chat_sent: i64,
    /// Chat runs not ended, or ended without a confirmed cleanup.
    pub chat_unconfirmed: i64,
    /// Run servers registered in T3 and not removed.
    pub servers_registered: i64,
}

impl Moment {
    pub fn facts(moments: &[Moment]) -> serde_json::Value {
        moments
            .iter()
            .map(|moment| {
                serde_json::json!({"run": moment.agent_run_id,
                    "chat_prepared": moment.chat_prepared, "chat_sent": moment.chat_sent,
                    "chat_unconfirmed": moment.chat_unconfirmed,
                    "servers_registered": moment.servers_registered})
            })
            .collect()
    }
}

pub struct ScriptedTerminal {
    database: DatabaseConnection,
    running: Mutex<BTreeSet<String>>,
    pub starts: Mutex<Vec<Moment>>,
    pub kills: Mutex<Vec<Moment>>,
}

impl ScriptedTerminal {
    pub fn new(database: DatabaseConnection) -> Arc<Self> {
        Arc::new(Self {
            database,
            running: Mutex::default(),
            starts: Mutex::default(),
            kills: Mutex::default(),
        })
    }

    pub fn is_running(&self, run: &str) -> bool {
        self.running.lock().unwrap().contains(run)
    }

    async fn count(&self, sql: &str, task: &str) -> i64 {
        self.database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                [task.into()],
            ))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<i64>(0).ok())
            .unwrap_or(-1)
    }

    async fn moment(&self, run: &str, task: &str) -> Moment {
        Moment {
            agent_run_id: run.to_owned(),
            chat_prepared: self
                .count(
                    "SELECT COUNT(*) FROM runs_launch_effects WHERE issue_id = ? \
                     AND host = 't3_thread' AND state IN ('prepared', 'leased')",
                    task,
                )
                .await,
            chat_sent: self
                .count(
                    "SELECT COUNT(*) FROM t3_thread_commands c JOIN agent_runs r \
                     ON r.id = c.agent_run_id WHERE r.issue_id = ? AND c.state <> 'pending'",
                    task,
                )
                .await,
            chat_unconfirmed: self
                .count(
                    "SELECT COUNT(*) FROM agent_runs r WHERE r.issue_id = ? \
                     AND r.host = 't3_thread' AND (r.ended_at IS NULL OR NOT EXISTS \
                     (SELECT 1 FROM t3_cleanup_journal j WHERE j.agent_run_id = r.id \
                      AND j.state = 'confirmed'))",
                    task,
                )
                .await,
            servers_registered: self
                .count(
                    "SELECT COUNT(*) FROM t3_run_servers s JOIN agent_runs r \
                     ON r.id = s.agent_run_id WHERE r.issue_id = ? \
                     AND s.registered_at IS NOT NULL AND s.removed_at IS NULL",
                    task,
                )
                .await,
        }
    }
}

#[async_trait]
impl TerminalLaunchRuntime for ScriptedTerminal {
    async fn observe(&self, agent_run_id: &str) -> TerminalRuntimeObservation {
        if !self.is_running(agent_run_id) {
            return TerminalRuntimeObservation::Missing;
        }
        TerminalRuntimeObservation::Running(VerifiedTerminalRuntime {
            tmux_session_name: PersistedSessionName::for_agent_run(agent_run_id)
                .unwrap()
                .into_string(),
            runtime_namespace: "p3-live-scripted".to_owned(),
        })
    }

    async fn materialize_and_create(
        &self,
        material: &launch_material::Model,
        _checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        let moment = self
            .moment(&material.agent_run_id, &material.issue_id)
            .await;
        self.starts.lock().unwrap().push(moment);
        self.running
            .lock()
            .unwrap()
            .insert(material.agent_run_id.clone());
        Ok(())
    }
}

#[async_trait]
impl TerminalCleanupRuntime for ScriptedTerminal {
    async fn inspect(&self, terminal: &session::Model) -> CleanupRuntimeObservation {
        if self.is_running(&terminal.agent_run_id) {
            CleanupRuntimeObservation::Running
        } else {
            CleanupRuntimeObservation::Missing
        }
    }

    async fn kill_verified(&self, terminal: &session::Model) -> CleanupKillResult {
        let moment = self.moment(&terminal.agent_run_id, &terminal.task_id).await;
        self.kills.lock().unwrap().push(moment);
        self.running.lock().unwrap().remove(&terminal.agent_run_id);
        CleanupKillResult::Killed
    }
}
