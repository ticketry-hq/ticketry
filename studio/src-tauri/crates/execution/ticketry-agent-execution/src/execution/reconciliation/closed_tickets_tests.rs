//! Which live runs the closed-ticket pass selects (CDN-3688).

use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Schema};
use ticketry_entities::{agent_run, issue, state, transition_occurrence};

use super::closing_runs;

const PROJECT: &str = "20000000000000000000000000000001";
const OPEN: &str = "30000000000000000000000000000001";
const DONE: &str = "30000000000000000000000000000002";
const CANCELLED: &str = "30000000000000000000000000000003";
const OPEN_TICKET: &str = "50000000000000000000000000000001";
const DONE_TICKET: &str = "50000000000000000000000000000002";
const CANCELLED_TICKET: &str = "50000000000000000000000000000003";
const REOPENED_TICKET: &str = "50000000000000000000000000000004";

async fn board() -> DatabaseConnection {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    db.execute_unprepared("PRAGMA foreign_keys=OFF")
        .await
        .unwrap();
    let ddl = Schema::new(DbBackend::Sqlite);
    for table in [
        ddl.create_table_from_entity(state::Entity),
        ddl.create_table_from_entity(issue::Entity),
        ddl.create_table_from_entity(agent_run::Entity),
        ddl.create_table_from_entity(transition_occurrence::Entity),
    ] {
        db.execute_raw(DbBackend::Sqlite.build(&table))
            .await
            .unwrap();
    }
    for (id, group) in [
        (OPEN, "started"),
        (DONE, "completed"),
        (CANCELLED, "cancelled"),
    ] {
        db.execute_unprepared(&format!(
            "INSERT INTO worktracker_state (id,project_id,name,\"group\",color,sort_order,is_protected,created_at,updated_at)
             VALUES ('{id}','{PROJECT}','{group}','{group}','',0,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    }
    for (number, (id, state)) in [
        (OPEN_TICKET, OPEN),
        (DONE_TICKET, DONE),
        (CANCELLED_TICKET, CANCELLED),
        (REOPENED_TICKET, OPEN),
    ]
    .into_iter()
    .enumerate()
    {
        db.execute_unprepared(&format!(
            "INSERT INTO worktracker_issue (id,project_id,type,issue_type_id,state_id,state_revision,name,sequence_id,is_archived,rank,description,workspace_tab_order,created_at,updated_at)
             VALUES ('{id}','{PROJECT}','task','{PROJECT}','{state}',1,'Ticket','{number}',0,'A','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    }
    db
}

async fn run(db: &DatabaseConnection, id: &str, issue: &str, started_at: &str) {
    run_with(db, id, issue, started_at, "task", None).await;
}

async fn run_with(
    db: &DatabaseConnection,
    id: &str,
    issue: &str,
    started_at: &str,
    scope: &str,
    ended_at: Option<&str>,
) {
    let ended_at = ended_at.map_or("NULL".to_owned(), |at| format!("'{at}'"));
    db.execute_unprepared(&format!(
        "INSERT INTO agent_runs (id,issue_id,status,started_at,ended_at,scope,launch_unattended,host,workflow_chat)
         VALUES ('{id}','{issue}','running','{started_at}',{ended_at},'{scope}',0,'terminal',0)"
    ))
    .await
    .unwrap();
}

async fn occurrence(db: &DatabaseConnection, id: &str, issue: &str, to_group: &str, at: &str) {
    db.execute_unprepared(&format!(
        "INSERT INTO worktracker_transitionoccurrence (occurrence_id,version,issue_id,project_id,issue_type_id,from_state_id,to_state_id,from_group,to_group,work_item_revision,workflow_revision,destination_auto_start,handoff,origin,committed_at)
         VALUES ('{id}',1,'{issue}','{PROJECT}','{PROJECT}','{OPEN}','{DONE}','started','{to_group}',1,1,0,0,'human','{at}')"
    ))
    .await
    .unwrap();
}

async fn selected(db: &DatabaseConnection) -> Vec<String> {
    let mut ids = closing_runs(db)
        .await
        .unwrap()
        .into_iter()
        .map(|run| run.id)
        .collect::<Vec<_>>();
    ids.sort();
    ids
}

#[tokio::test]
async fn selects_live_task_runs_on_tickets_in_either_closed_group() {
    let db = board().await;
    run(&db, "open", OPEN_TICKET, "2026-12-10T08:00:00Z").await;
    run(&db, "done", DONE_TICKET, "2026-12-10T08:00:00Z").await;
    // A run recorded with the hyphenated ticket identity is still found.
    let hyphenated = uuid::Uuid::parse_str(CANCELLED_TICKET)
        .unwrap()
        .hyphenated()
        .to_string();
    run(&db, "cancelled", &hyphenated, "2026-12-10T08:00:00Z").await;
    run_with(
        &db,
        "ended",
        DONE_TICKET,
        "2026-12-10T08:00:00Z",
        "task",
        Some("2026-12-10T09:00:00Z"),
    )
    .await;
    run_with(
        &db,
        "module-shell",
        DONE_TICKET,
        "2026-12-10T08:00:00Z",
        "module",
        None,
    )
    .await;
    run_with(
        &db,
        "task-shell",
        DONE_TICKET,
        "2026-12-10T08:00:00Z",
        "shell",
        None,
    )
    .await;

    assert_eq!(selected(&db).await, ["cancelled", "done"]);
}

#[tokio::test]
async fn a_close_since_the_run_started_selects_it_even_after_a_reopen() {
    let db = board().await;
    occurrence(
        &db,
        "earlier-close",
        REOPENED_TICKET,
        "completed",
        "2026-12-10 07:00:00",
    )
    .await;
    occurrence(
        &db,
        "close",
        REOPENED_TICKET,
        "cancelled",
        "2026-12-10 09:00:00",
    )
    .await;
    occurrence(
        &db,
        "later-move",
        REOPENED_TICKET,
        "started",
        "2026-12-10 11:00:00",
    )
    .await;
    // Started before the latest close: legacy naive and offset spellings.
    run(
        &db,
        "naive-before",
        REOPENED_TICKET,
        "2026-12-10 08:59:59.5",
    )
    .await;
    run(
        &db,
        "offset-before",
        REOPENED_TICKET,
        "2026-12-10T10:30:00+02:00",
    )
    .await;
    // Started at or after it: the reopened ticket's new runs stay live,
    // except one that started in the very instant of the close.
    run(&db, "same-instant", REOPENED_TICKET, "2026-12-10T09:00:00Z").await;
    run(&db, "after", REOPENED_TICKET, "2026-12-10T09:00:00.001Z").await;
    run(
        &db,
        "offset-after",
        REOPENED_TICKET,
        "2026-12-10T05:00:01-04:00",
    )
    .await;
    // An open ticket that never closed keeps its run.
    run(&db, "never-closed", OPEN_TICKET, "2026-12-10T08:00:00Z").await;

    assert_eq!(
        selected(&db).await,
        ["naive-before", "offset-before", "same-instant"]
    );
}

#[tokio::test]
async fn ended_runs_alone_select_nothing() {
    let db = board().await;
    run_with(
        &db,
        "ended",
        DONE_TICKET,
        "2026-12-10T08:00:00Z",
        "task",
        Some("2026-12-10T09:00:00Z"),
    )
    .await;
    assert!(selected(&db).await.is_empty());
}

async fn received(db: &DatabaseConnection, change: &str, issue: &str, state: &str, at: &str) {
    db.execute_unprepared(&format!(
        "INSERT INTO board_received_state_moves (change_id,issue_id,state_id,author_mac_id,received_at)
         VALUES ('{change}','{issue}','{state}','other-mac','{at}')"
    ))
    .await
    .unwrap();
}

/// CDN-3688: a close then reopen made on another Mac while this one was away
/// leaves no local occurrence and an open ticket. The close counts from the
/// moment this Mac received it.
#[tokio::test]
async fn a_received_close_selects_runs_started_before_its_receipt_after_a_reopen() {
    let db = board().await;
    ticketry_runs::install_board_received_state_moves(&db)
        .await
        .unwrap();
    received(&db, "close", REOPENED_TICKET, DONE, "2026-12-10T09:00:00Z").await;
    received(&db, "reopen", REOPENED_TICKET, OPEN, "2026-12-10T09:00:00Z").await;
    // A move into an open state ends nothing on another ticket.
    received(&db, "moved", OPEN_TICKET, OPEN, "2026-12-10T09:00:00Z").await;
    run(&db, "before", REOPENED_TICKET, "2026-12-10T08:00:00Z").await;
    run(&db, "same-instant", REOPENED_TICKET, "2026-12-10T09:00:00Z").await;
    run(&db, "after", REOPENED_TICKET, "2026-12-10T09:00:00.001Z").await;
    run(&db, "open", OPEN_TICKET, "2026-12-10T08:00:00Z").await;
    assert_eq!(selected(&db).await, ["before", "same-instant"]);

    // A later received close takes over from an earlier local one.
    occurrence(&db, "local", REOPENED_TICKET, "completed", "2026-12-10 07:00:00").await;
    assert_eq!(selected(&db).await, ["before", "same-instant"]);
}
