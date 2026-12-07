//! The journal rows a ticket launch owns: its `thread.create` (step 1) and
//! its first `message.dispatch` (step 2), journaled in the launch
//! transaction without payloads. The sender saves both payloads once, behind
//! its first fence; a create with no payload was never sent.

use sea_orm::{ConnectionTrait, DbErr};

use super::{row, statement, CommandJournal, JournaledCommand, COLUMNS};

/// A ticket launch's two journal rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchSteps {
    pub(crate) create: JournaledCommand,
    pub(crate) first_message: JournaledCommand,
}

/// What saving a payload did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PayloadSave {
    /// Written now.
    Saved,
    /// The same payload was already saved.
    Unchanged,
    /// A different payload was already saved: a launch conflict.
    Conflict,
    /// The row is no longer pending (the run's end rejected it).
    NotPending,
}

impl CommandJournal {
    /// The run's ticket launch rows; `None` for a Conversation's launch.
    pub(crate) async fn launch_steps<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<Option<LaunchSteps>, DbErr> {
        let rows = connection
            .query_all_raw(statement(
                &format!(
                    "SELECT {COLUMNS} FROM t3_thread_commands
                     WHERE agent_run_id = ? AND launch_step IN (1, 2)
                     ORDER BY launch_step"
                ),
                vec![agent_run_id.into()],
            ))
            .await?;
        let mut create = None;
        let mut first_message = None;
        for result in &rows {
            let Some(command) = row(result)? else {
                continue;
            };
            match command.launch_step {
                1 => create = Some(command),
                _ => first_message = Some(command),
            }
        }
        Ok(create
            .zip(first_message)
            .map(|(create, first_message)| LaunchSteps {
                create,
                first_message,
            }))
    }

    /// Writes a pending row's payload once.
    pub(crate) async fn save_payload_in<C: ConnectionTrait>(
        connection: &C,
        command_id: &str,
        payload: &str,
    ) -> Result<PayloadSave, DbErr> {
        let written = connection
            .execute_raw(statement(
                "UPDATE t3_thread_commands SET payload = ?
                 WHERE command_id = ? AND payload IS NULL AND state = 'pending'",
                vec![payload.into(), command_id.into()],
            ))
            .await?
            .rows_affected();
        if written == 1 {
            return Ok(PayloadSave::Saved);
        }
        let found = connection
            .query_one_raw(statement(
                "SELECT payload, state FROM t3_thread_commands WHERE command_id = ?",
                vec![command_id.into()],
            ))
            .await?;
        let Some(found) = found else {
            return Err(DbErr::RecordNotFound(format!(
                "no journaled command {command_id}"
            )));
        };
        let saved: Option<String> = found.try_get("", "payload")?;
        let state: String = found.try_get("", "state")?;
        Ok(match saved.as_deref() {
            _ if state == "rejected" => PayloadSave::NotPending,
            Some(saved) if saved == payload => PayloadSave::Unchanged,
            Some(_) => PayloadSave::Conflict,
            None => PayloadSave::NotPending,
        })
    }

    /// Whether the row is already accepted, as a step resent after a crash
    /// finds it when its first answer was recorded.
    pub(crate) async fn is_accepted<C: ConnectionTrait>(
        connection: &C,
        command_id: &str,
    ) -> Result<bool, DbErr> {
        Ok(connection
            .query_one_raw(statement(
                "SELECT 1 FROM t3_thread_commands WHERE command_id = ? AND state = 'accepted'",
                vec![command_id.into()],
            ))
            .await?
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{digest, CommandKind};
    use super::*;
    use crate::test_store;

    fn step(command_id: &str, kind: CommandKind, launch_step: i64) -> JournaledCommand {
        JournaledCommand {
            command_id: command_id.into(),
            agent_run_id: "run-1".into(),
            kind,
            thread_id: "thread-1".into(),
            message_id: (launch_step == 2).then(|| "message-1".into()),
            payload_digest: digest(&["a"]),
            payload: None,
            state: "pending".into(),
            launch_step,
        }
    }

    async fn journaled() -> (tempfile::TempDir, sea_orm::DatabaseConnection) {
        let (directory, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
        for command in [
            step("create-1", CommandKind::LaunchThread, 1),
            step("first-1", CommandKind::DispatchMessage, 2),
        ] {
            CommandJournal::record_in(&database, &command)
                .await
                .unwrap();
        }
        (directory, database)
    }

    #[tokio::test]
    async fn the_launch_rows_are_read_together_and_never_replayed() {
        let (_directory, database) = journaled().await;
        let steps = CommandJournal::launch_steps(&database, "run-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(steps.create.command_id, "create-1");
        assert_eq!(steps.first_message.command_id, "first-1");
        assert!(CommandJournal::runs_with_pending_follow_ups(&database)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            CommandJournal::launch_command(&database, "run-1")
                .await
                .unwrap()
                .unwrap()
                .command_id,
            "create-1"
        );
        assert_eq!(
            CommandJournal::launch_steps(&database, "other")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn a_payload_is_saved_once() {
        let (_directory, database) = journaled().await;
        let save = |payload: &'static str| {
            let database = database.clone();
            async move {
                CommandJournal::save_payload_in(&database, "create-1", payload)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(save("{\"a\":1}").await, PayloadSave::Saved);
        assert_eq!(save("{\"a\":1}").await, PayloadSave::Unchanged);
        assert_eq!(save("{\"a\":2}").await, PayloadSave::Conflict);
        CommandJournal::mark_rejected(&database, "first-1", "run_ended")
            .await
            .unwrap();
        assert_eq!(
            CommandJournal::save_payload_in(&database, "first-1", "{}")
                .await
                .unwrap(),
            PayloadSave::NotPending
        );
    }
}
