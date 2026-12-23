//! Whether T3's own store holds anything it would act on by itself.
//!
//! T3 has no call that says "nothing is scheduled", so the store of
//! Ticketry's own T3 home is read, never written. Only a store that can be
//! read in full and shows nothing counts as quiet: a missing table, a changed
//! column or a locked file all mean "busy". The release is pinned, so the
//! schema changes only with the pin.

use std::path::Path;

use sea_orm::{ConnectOptions, ConnectionTrait, Database, DbBackend, DbErr, Statement};
use ticketry_entities::bound_sqlite_connection_memory;

/// Each line is something that needs T3 running with nobody connected to it:
/// work in progress, work due later, or a client of its own such as a phone.
/// Ticketry's sign-ins and its chat views' do not count: they connect again.
/// Nor does the administrator's link T3 makes for itself at every start: it is
/// only printed to T3's own output, which Ticketry throws away.
const ACTIVE: &str = "
    SELECT EXISTS (SELECT 1 FROM orchestration_v2_projection_runs WHERE completed_at IS NULL)
        OR EXISTS (SELECT 1 FROM orchestration_v2_projection_runtime_requests
                   WHERE resolved_at IS NULL)
        OR EXISTS (SELECT 1 FROM orchestration_v2_effect_outbox WHERE completed_at IS NULL)
        OR EXISTS (SELECT 1 FROM scheduled_tasks WHERE enabled <> 0)
        OR EXISTS (SELECT 1 FROM scheduled_task_webhook_pending)
        OR EXISTS (SELECT 1 FROM workflow_runs WHERE ended_at IS NULL)
        OR EXISTS (SELECT 1 FROM workflow_triggers)
        OR EXISTS (SELECT 1 FROM workflow_hooks)
        OR EXISTS (SELECT 1 FROM pending_settle_scripts)
        OR EXISTS (SELECT 1 FROM peer_environment_links)
        OR EXISTS (SELECT 1 FROM issue_tracker_accounts)
        OR EXISTS (SELECT 1 FROM projection_thread_pull_requests)
        OR EXISTS (SELECT 1 FROM auth_sessions
                   WHERE revoked_at IS NULL AND datetime(expires_at) > datetime('now')
                     AND COALESCE(client_label, '')
                         NOT IN ('ticketry-chat-host', 'ticketry-chat'))
        OR EXISTS (SELECT 1 FROM auth_pairing_links
                   WHERE revoked_at IS NULL AND consumed_at IS NULL
                     AND datetime(expires_at) > datetime('now')
                     AND subject <> 'administrative-bootstrap'
                     AND COALESCE(label, '') <> 'ticketry-chat')
        AS active";

/// True only when the store of `t3_home` was read and shows nothing to do.
pub(crate) async fn store_is_quiet(t3_home: &Path) -> bool {
    matches!(
        active(&t3_home.join("userdata").join("statev2.sqlite")).await,
        Ok(false)
    )
}

async fn active(store: &Path) -> Result<bool, DbErr> {
    let mut options = ConnectOptions::new("sqlite::memory:");
    options.max_connections(1).sqlx_logging(false);
    let file = store.to_path_buf();
    bound_sqlite_connection_memory(&mut options, move |sqlite| {
        sqlite
            .in_memory(false)
            .shared_cache(false)
            .filename(&file)
            .read_only(true)
    });
    let database = Database::connect(options).await?;
    let row = database
        .query_one_raw(Statement::from_string(DbBackend::Sqlite, ACTIVE))
        .await;
    database.close().await?;
    row?.ok_or_else(|| DbErr::RecordNotFound("activity".into()))?
        .try_get::<bool>("", "active")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tables above, with the columns they are read by.
    const SCHEMA: &str = "
        CREATE TABLE orchestration_v2_projection_runs (completed_at TEXT);
        CREATE TABLE orchestration_v2_projection_runtime_requests (resolved_at TEXT);
        CREATE TABLE orchestration_v2_effect_outbox (completed_at TEXT);
        CREATE TABLE scheduled_tasks (enabled INTEGER);
        CREATE TABLE scheduled_task_webhook_pending (delivery_id TEXT);
        CREATE TABLE workflow_runs (ended_at TEXT);
        CREATE TABLE workflow_triggers (trigger_id TEXT);
        CREATE TABLE workflow_hooks (hook_id TEXT);
        CREATE TABLE pending_settle_scripts (thread_id TEXT);
        CREATE TABLE peer_environment_links (environment_id TEXT);
        CREATE TABLE issue_tracker_accounts (tracker TEXT);
        CREATE TABLE projection_thread_pull_requests (thread_id TEXT);
        CREATE TABLE auth_sessions (client_label TEXT, expires_at TEXT, revoked_at TEXT);
        CREATE TABLE auth_pairing_links
            (subject TEXT, label TEXT, expires_at TEXT, consumed_at TEXT, revoked_at TEXT);";

    /// Writes a store with nothing to do into `t3_home`, then runs `sql`.
    pub(crate) async fn write_store(t3_home: &Path, sql: &str) {
        let folder = t3_home.join("userdata");
        std::fs::create_dir_all(&folder).unwrap();
        let store = folder.join("statev2.sqlite");
        let fresh = !store.exists();
        let database = Database::connect(format!("sqlite://{}?mode=rwc", store.display()))
            .await
            .unwrap();
        if fresh {
            database.execute_unprepared(SCHEMA).await.unwrap();
        }
        database.execute_unprepared(sql).await.unwrap();
        database.close().await.unwrap();
    }

    async fn quiet_after(sql: &str) -> bool {
        let home = tempfile::tempdir().unwrap();
        write_store(home.path(), sql).await;
        store_is_quiet(home.path()).await
    }

    #[tokio::test]
    async fn finished_work_and_ticketrys_own_sign_ins_are_quiet() {
        assert!(
            quiet_after(
                "INSERT INTO orchestration_v2_projection_runs VALUES ('2026-12-01T00:00:00Z');
                 INSERT INTO scheduled_tasks VALUES (0);
                 INSERT INTO workflow_runs VALUES ('2026-12-01T00:00:00Z');
                 INSERT INTO auth_sessions VALUES
                     ('ticketry-chat-host', '2999-01-01T00:00:00Z', NULL),
                     ('ticketry-chat', '2999-01-01T00:00:00Z', NULL),
                     ('ticketry-phone', '2999-01-01T00:00:00Z', '2026-12-01T00:00:00Z'),
                     ('ticketry-phone', '2020-01-01T00:00:00Z', NULL);
                 INSERT INTO auth_pairing_links VALUES
                     ('administrative-bootstrap', NULL, '2999-01-01T00:00:00Z', NULL, NULL),
                     ('one-time-token', 'ticketry-chat', '2999-01-01T00:00:00Z', NULL, NULL);"
            )
            .await
        );
    }

    #[tokio::test]
    async fn anything_t3_would_act_on_or_serve_by_itself_is_not_quiet() {
        for sql in [
            "INSERT INTO orchestration_v2_projection_runs VALUES (NULL)",
            "INSERT INTO orchestration_v2_projection_runtime_requests VALUES (NULL)",
            "INSERT INTO orchestration_v2_effect_outbox VALUES (NULL)",
            "INSERT INTO scheduled_tasks VALUES (1)",
            "INSERT INTO scheduled_task_webhook_pending VALUES ('d')",
            "INSERT INTO workflow_runs VALUES (NULL)",
            "INSERT INTO workflow_triggers VALUES ('t')",
            "INSERT INTO workflow_hooks VALUES ('h')",
            "INSERT INTO pending_settle_scripts VALUES ('t')",
            "INSERT INTO peer_environment_links VALUES ('e')",
            "INSERT INTO issue_tracker_accounts VALUES ('linear')",
            "INSERT INTO projection_thread_pull_requests VALUES ('t')",
            "INSERT INTO auth_sessions VALUES ('ticketry-phone', '2999-01-01T00:00:00Z', NULL)",
            "INSERT INTO auth_sessions VALUES (NULL, '2999-01-01T00:00:00Z', NULL)",
            "INSERT INTO auth_pairing_links VALUES
                 ('one-time-token', 'ticketry-phone', '2999-01-01T00:00:00Z', NULL, NULL)",
            "INSERT INTO auth_pairing_links VALUES
                 ('one-time-token', NULL, '2999-01-01T00:00:00Z', NULL, NULL)",
        ] {
            assert!(!quiet_after(sql).await, "{sql}");
        }
    }

    #[tokio::test]
    async fn a_store_that_cannot_be_read_in_full_is_not_quiet() {
        let home = tempfile::tempdir().unwrap();
        assert!(!store_is_quiet(home.path()).await, "no store");
        assert!(
            !quiet_after("DROP TABLE workflow_hooks").await,
            "another schema"
        );
    }
}
