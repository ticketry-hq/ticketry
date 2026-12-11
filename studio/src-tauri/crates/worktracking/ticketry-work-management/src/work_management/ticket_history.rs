//! WorkTracker-owned history migration and transactional state-move append.

use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, DatabaseConnection, DatabaseTransaction,
    DbBackend, DbErr, Statement, TransactionTrait,
};
use serde_json::json;
use ticketry_entities::TicketHistoryActiveModel;

pub(super) async fn ensure_schema(database: &DatabaseConnection) -> Result<(), DbErr> {
    if has_table(database, "worktracker_ticket_history").await? {
        return install_mac_names(database).await;
    }
    let transaction = database.begin().await?;
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS worktracker_ticket_history (
                id TEXT NOT NULL PRIMARY KEY,
                issue_id TEXT NOT NULL REFERENCES worktracker_issue(id) ON DELETE CASCADE,
                project_id TEXT NOT NULL REFERENCES worktracker_project(id) ON DELETE CASCADE,
                kind TEXT NOT NULL CHECK(kind IN ('state_move', 'settlement', 'file_too_large')),
                occurred_at TEXT NOT NULL,
                field TEXT NOT NULL,
                winning_value TEXT NOT NULL CHECK(json_valid(winning_value)),
                replaced_value TEXT NOT NULL CHECK(json_valid(replaced_value)),
                winning_mac_id TEXT,
                replaced_mac_id TEXT,
                winning_mac_name TEXT,
                replaced_mac_name TEXT,
                winning_person_label TEXT,
                replaced_person_label TEXT
            );
            CREATE INDEX IF NOT EXISTS worktracker_history_issue_time
                ON worktracker_ticket_history(issue_id, occurred_at DESC, id DESC);
            CREATE TRIGGER IF NOT EXISTS worktracker_history_immutable
                BEFORE UPDATE ON worktracker_ticket_history
                BEGIN SELECT RAISE(ABORT, 'ticket history is immutable'); END;",
        )
        .await?;
    if has_table(&transaction, "worktracker_state").await?
        && has_table(&transaction, "worktracker_issue").await?
        && has_table(&transaction, "worktracker_project").await?
    {
        transaction
            .execute_unprepared(
                "INSERT OR IGNORE INTO worktracker_ticket_history
                    (id, issue_id, project_id, kind, occurred_at, field, winning_value, replaced_value)
                 SELECT occurrence.occurrence_id, occurrence.issue_id, occurrence.project_id,
                    'state_move', COALESCE(strftime('%Y-%m-%dT%H:%M:%fZ', occurrence.committed_at), occurrence.committed_at), 'state',
                    json_quote(COALESCE(destination.name, 'Removed state')),
                    json_quote(COALESCE(source.name, 'Removed state'))
                 FROM worktracker_transitionoccurrence occurrence
                 JOIN worktracker_issue issue ON issue.id = occurrence.issue_id
                 LEFT JOIN worktracker_state source ON source.id = occurrence.from_state_id
                 LEFT JOIN worktracker_state destination ON destination.id = occurrence.to_state_id;",
            )
            .await?;
    }
    transaction.commit().await
}

async fn install_mac_names(database: &DatabaseConnection) -> Result<(), DbErr> {
    let existing = database.query_one_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT 1 FROM pragma_table_info('worktracker_ticket_history') WHERE name = 'winning_mac_name'",
    )).await?;
    if existing.is_some() {
        return Ok(());
    }
    let transaction = database.begin().await?;
    transaction
        .execute_unprepared(
            "ALTER TABLE worktracker_ticket_history ADD COLUMN winning_mac_name TEXT;
         ALTER TABLE worktracker_ticket_history ADD COLUMN replaced_mac_name TEXT;",
        )
        .await?;
    transaction.commit().await
}

pub(super) async fn append_state_move(
    transaction: &DatabaseTransaction,
    occurrence: &ticketry_entities::transition_occurrence::Model,
    from_name: &str,
    to_name: &str,
) -> Result<(), DbErr> {
    let actor = ticketry_settings::local_board_actor(transaction).await?;
    let mac = match &actor {
        Some(actor) => Some(actor.mac_id.clone()),
        None => ticketry_settings::local_board_mac_id(transaction).await?,
    };
    TicketHistoryActiveModel {
        id: Set(occurrence.occurrence_id.clone()),
        issue_id: Set(occurrence.issue_id.clone()),
        project_id: Set(occurrence.project_id.clone()),
        kind: Set("state_move".to_owned()),
        occurred_at: Set(occurrence
            .committed_at
            .and_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        field: Set("state".to_owned()),
        winning_value: Set(json!(to_name)),
        replaced_value: Set(json!(from_name)),
        winning_mac_id: Set(mac),
        winning_mac_name: Set(actor.as_ref().map(|actor| actor.mac_name.clone())),
        winning_person_label: Set(actor.map(|actor| actor.person_name)),
        ..Default::default()
    }
    .insert(transaction)
    .await?;
    Ok(())
}

async fn has_table(database: &impl ConnectionTrait, name: &str) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
            [name.into()],
        ))
        .await?
        .is_some())
}
