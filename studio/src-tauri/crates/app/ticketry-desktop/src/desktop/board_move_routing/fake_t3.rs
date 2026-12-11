//! Scripted Move observations and chat settlement. Commands can use the
//! attached host's Preview dial or the in-process receiver for fault cases.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

use async_trait::async_trait;
use sea_orm::{
    sea_query::Expr, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter,
};
use serde_json::json;
use ticketry_chat_host::AttachedHost;
use ticketry_entities::agent_run;
use ticketry_launch::{ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding};
use ticketry_runs::{
    LaunchIntent, LaunchOutcome, LaunchPreparationParticipant, RunsPersistenceError,
    RunsPersistenceErrorCode, RunsServices,
};
use ticketry_terminal::TerminalLaunchService;
use ticketry_workspace_runtime::{MoveCodeError, WorktreeOperations};
use tokio::sync::Notify;

use crate::desktop::board_commands::{
    answer,
    move_links::{MoveLinks, MoveRoute},
    BoardCommand, BoardCommandOutcome, BoardCommandRuntime,
};

/// One Mac's command side, owned so the fake can answer as that Mac.
#[derive(Clone)]
pub(super) struct MacSide {
    pub(super) database: DatabaseConnection,
    pub(super) data_directory: PathBuf,
    pub(super) mac_id: String,
    pub(super) environment: String,
    pub(super) terminal_launch: TerminalLaunchService,
    pub(super) host: Arc<AttachedHost>,
    pub(super) worktrees: WorktreeOperations,
}

impl MacSide {
    pub(super) fn runtime(&self) -> BoardCommandRuntime<'_> {
        BoardCommandRuntime {
            database: &self.database,
            data_directory: &self.data_directory,
            local_mac: &self.mac_id,
            terminal_launch: &self.terminal_launch,
            host: &self.host,
            environment: &self.environment,
            worktrees: Some(&self.worktrees),
        }
    }
}

/// Holds one named command at the receiving Mac until released.
pub(super) struct Hold {
    pub(super) operation: &'static str,
    pub(super) entered: Arc<Notify>,
    pub(super) release: Arc<Notify>,
}

#[derive(Default)]
pub(super) struct FakeT3 {
    sides: Mutex<HashMap<String, MacSide>>,
    commands_over_preview: bool,
    pub(super) busy_thread: Mutex<Option<String>>,
    pub(super) destination_signed_out: AtomicBool,
    /// The next reply to this operation is lost after the receiver handled it.
    pub(super) lose_reply: Mutex<Option<&'static str>>,
    pub(super) hold: Mutex<Option<Hold>>,
    /// Every operation sent, in order, as `operation@receiver`.
    pub(super) sent: Mutex<Vec<String>>,
}

impl FakeT3 {
    pub(super) fn new(commands_over_preview: bool) -> Self {
        Self {
            commands_over_preview,
            ..Self::default()
        }
    }

    pub(super) fn add(&self, side: MacSide) {
        self.sides.lock().unwrap().insert(side.mac_id.clone(), side);
    }

    fn side(&self, mac: &str) -> Result<MacSide, MoveCodeError> {
        self.sides
            .lock()
            .unwrap()
            .get(mac)
            .cloned()
            .ok_or(MoveCodeError::DestinationUnreachable)
    }

    pub(super) fn sent(&self, operation: &str) -> usize {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| entry.split('@').next() == Some(operation))
            .count()
    }
}

pub(super) fn original_link(environment: &str, thread: &str) -> String {
    format!("https://{environment}.t3.invalid/chat/{thread}")
}

#[async_trait]
impl MoveLinks for FakeT3 {
    async fn thread_is_idle(&self, _environment: &str, thread: &str) -> Result<bool, ()> {
        Ok(self.busy_thread.lock().unwrap().as_deref() != Some(thread))
    }

    async fn original_chat_url(&self, environment: &str, thread: &str) -> Result<String, ()> {
        Ok(original_link(environment, thread))
    }

    async fn provider_signed_in(&self, provider: &str) -> bool {
        provider == "codex" && !self.destination_signed_out.load(Ordering::SeqCst)
    }

    async fn request(
        &self,
        route: MoveRoute<'_>,
        command: &BoardCommand,
    ) -> Result<BoardCommandOutcome, MoveCodeError> {
        let wire = serde_json::to_value(command).unwrap();
        let operation = wire["operation"].as_str().unwrap().to_owned();
        let side = self.side(route.peer_mac)?;
        self.sent
            .lock()
            .unwrap()
            .push(format!("{operation}@{}", side.mac_id));
        if self.commands_over_preview {
            let source = self.side(route.local_mac)?;
            return MoveLinks::request(source.host.as_ref(), route, command).await;
        }
        let held = {
            let hold = self.hold.lock().unwrap();
            hold.as_ref()
                .filter(|hold| hold.operation == operation)
                .map(|hold| (hold.entered.clone(), hold.release.clone()))
        };
        if let Some((entered, release)) = held {
            entered.notify_one();
            release.notified().await;
        }
        let received: BoardCommand = serde_json::from_value(wire).unwrap();
        let outcome = answer(side.runtime(), route.local_mac, received)
            .await
            .map_err(|_| MoveCodeError::DestinationUnreachable)?;
        let lost = {
            let mut lose = self.lose_reply.lock().unwrap();
            if lose.is_some_and(|lost| lost == operation) {
                lose.take()
            } else {
                None
            }
        };
        if lost.is_some() {
            return Err(MoveCodeError::DestinationUnreachable);
        }
        Ok(serde_json::from_value(serde_json::to_value(outcome).unwrap()).unwrap())
    }
}

/// The destination's chat host. Preparation names the thread inside the
/// launch transaction, as the real participant does; start settles the
/// effect `applied` with that thread.
pub(super) struct FakeChatHost {
    pub(super) database: DatabaseConnection,
    pub(super) environment: String,
    pub(super) starts: Mutex<Vec<ChatStartRequest>>,
}

#[async_trait]
impl LaunchPreparationParticipant for FakeChatHost {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if reused {
            return Ok(());
        }
        let changed = agent_run::Entity::update_many()
            .col_expr(
                agent_run::Column::T3EnvironmentId,
                Expr::value(self.environment.clone()),
            )
            .col_expr(
                agent_run::Column::T3ThreadId,
                Expr::value(format!("fresh-{}", uuid::Uuid::new_v4())),
            )
            .filter(agent_run::Column::Id.eq(&intent.agent_run_id))
            .filter(agent_run::Column::T3ThreadId.is_null())
            .exec(transaction)
            .await
            .map_err(|error| {
                RunsPersistenceError::new(RunsPersistenceErrorCode::Storage, error.to_string())
            })?
            .rows_affected;
        if changed == 1 {
            Ok(())
        } else {
            Err(RunsPersistenceError::new(
                RunsPersistenceErrorCode::LaunchConflict,
                "The chat run already names a thread.",
            ))
        }
    }
}

#[async_trait]
impl RunHost for FakeChatHost {
    fn accepts_environment(&self, environment: Option<&str>, _for_ticket: bool) -> bool {
        environment == Some(self.environment.as_str())
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        let thread = agent_run::Entity::find_by_id(&request.agent_run_id)
            .one(&self.database)
            .await
            .ok()
            .flatten()
            .and_then(|run| run.t3_thread_id)
            .ok_or(RunHostError::Unavailable)?;
        self.starts.lock().unwrap().push(request.clone());
        RunsServices::new(self.database.clone())
            .effects()
            .record_outcome(
                &request.effect_id,
                &request.lease_owner,
                LaunchOutcome::Applied {
                    runtime_evidence: json!({"t3ThreadId": thread, "adopted": false}),
                },
            )
            .await
            .map(|_| ())
            .map_err(|error| RunHostError::Storage {
                message: error.to_string(),
            })
    }

    async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
        Ok(())
    }

    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }

    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Ended)
    }

    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}
