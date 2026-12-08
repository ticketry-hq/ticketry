//! Keyed follow-ups: a caller's key (its root Automation Attempt) names one
//! `message.dispatch` row per run for good. The first caller to journal the
//! key owns the row and sends it; every later caller, and recovery, answers
//! from that row.

use sea_orm::{ConnectionTrait, DbErr, Value};

use super::{row, statement, CommandJournal, JournaledCommand, COLUMNS};

/// Who holds a keyed row after journaling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeyedRecord {
    /// This call wrote the row; it alone sends it.
    Journaled,
    /// The key already had a row (another call wrote it first); it is
    /// answered from, never sent again.
    Existing(JournaledCommand),
}

impl CommandJournal {
    /// The row `key` already owns for `agent_run_id`, in any state.
    pub(crate) async fn dispatch_for_key<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
        key: &str,
    ) -> Result<Option<JournaledCommand>, DbErr> {
        let found = connection
            .query_one_raw(statement(
                &format!(
                    "SELECT {COLUMNS} FROM t3_thread_commands
                     WHERE agent_run_id = ? AND delivery_key = ?"
                ),
                vec![agent_run_id.into(), key.into()],
            ))
            .await?;
        match found {
            Some(result) => row(&result),
            None => Ok(None),
        }
    }

    /// Journals `command` (a pending `message.dispatch`) under `key`. A key
    /// that already has a row for the run keeps it: the insert does nothing
    /// and the existing row is returned, never a storage error.
    pub(crate) async fn record_keyed_dispatch_in<C: ConnectionTrait>(
        connection: &C,
        command: &JournaledCommand,
        key: &str,
    ) -> Result<KeyedRecord, DbErr> {
        let values: Vec<Value> = vec![
            command.command_id.clone().into(),
            command.agent_run_id.clone().into(),
            command.kind.as_str().into(),
            command.thread_id.clone().into(),
            command.message_id.clone().into(),
            command.payload_digest.clone().into(),
            command.payload.clone().into(),
            super::now().into(),
            key.into(),
        ];
        let inserted = connection
            .execute_raw(statement(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, message_id, payload_digest,
                  payload, state, created_at, launch_step, delivery_key)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'pending', ?, 0, ?)
                 ON CONFLICT DO NOTHING",
                values,
            ))
            .await?;
        if inserted.rows_affected() == 1 {
            return Ok(KeyedRecord::Journaled);
        }
        Self::dispatch_for_key(connection, &command.agent_run_id, key)
            .await?
            .map(KeyedRecord::Existing)
            .ok_or_else(|| {
                DbErr::Custom(format!(
                    "follow-up {} was not journaled and its key has no row",
                    command.command_id
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_journal::{digest, CommandKind};
    use crate::test_store;

    fn follow_up(command_id: &str) -> JournaledCommand {
        JournaledCommand {
            command_id: command_id.into(),
            agent_run_id: "run-1".into(),
            kind: CommandKind::DispatchMessage,
            thread_id: "thread-1".into(),
            message_id: Some(format!("message-{command_id}")),
            payload_digest: digest(&[command_id]),
            payload: Some(format!("{{\"commandId\":\"{command_id}\"}}")),
            state: "pending".into(),
            launch_step: 0,
        }
    }

    #[tokio::test]
    async fn a_key_journals_one_row_and_answers_later_callers_from_it() {
        let (_dir, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
        assert_eq!(
            CommandJournal::dispatch_for_key(&database, "run-1", "root-1")
                .await
                .unwrap(),
            None
        );
        let first = CommandJournal::record_keyed_dispatch_in(&database, &follow_up("a"), "root-1")
            .await
            .unwrap();
        assert_eq!(first, KeyedRecord::Journaled);
        let second = CommandJournal::record_keyed_dispatch_in(&database, &follow_up("b"), "root-1")
            .await
            .unwrap();
        let KeyedRecord::Existing(held) = second else {
            panic!("the key already had a row: {second:?}");
        };
        assert_eq!(held.command_id, "a", "the first row is kept");
        CommandJournal::mark_rejected(&database, "a", "refused")
            .await
            .unwrap();
        let found = CommandJournal::dispatch_for_key(&database, "run-1", "root-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!((found.command_id.as_str(), found.state.as_str()), ("a", "rejected"));
        let other = CommandJournal::record_keyed_dispatch_in(&database, &follow_up("c"), "root-2")
            .await
            .unwrap();
        assert_eq!(other, KeyedRecord::Journaled, "another key is its own row");
    }

    #[tokio::test]
    async fn two_concurrent_keyed_inserts_end_with_one_row_both_callers_hold() {
        let (_dir, database) = test_store::open().await;
        test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
        let record = |command_id: &'static str| {
            let database = database.clone();
            tokio::spawn(async move {
                CommandJournal::record_keyed_dispatch_in(&database, &follow_up(command_id), "root-1")
                    .await
            })
        };
        let (left, right) = (record("left"), record("right"));
        let (left, right) = (left.await.unwrap().unwrap(), right.await.unwrap().unwrap());
        let journaled = [&left, &right]
            .iter()
            .filter(|record| ***record == KeyedRecord::Journaled)
            .count();
        assert_eq!(journaled, 1, "exactly one caller sends: {left:?} {right:?}");
        let held = CommandJournal::dispatch_for_key(&database, "run-1", "root-1")
            .await
            .unwrap()
            .unwrap();
        for record in [left, right] {
            if let KeyedRecord::Existing(row) = record {
                assert_eq!(row, held);
            }
        }
        let rows = test_store::scalar::<i64>(
            &database,
            "SELECT COUNT(*) FROM t3_thread_commands WHERE delivery_key = 'root-1'",
        )
        .await;
        assert_eq!(rows, Some(1));
    }
}
