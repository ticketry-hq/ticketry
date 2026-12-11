//! Blocker writes made over MCP publish the same durable WorkItem fact as any
//! other WorkItem edit, so the UI and every other Mac on the Board hear about a
//! dependency an agent added. Each tool is driven over the socket exactly as
//! an agent calls it, and the committed outbox row is the evidence.

use std::path::Path;

use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::{json, Value};

use super::super::test_support::SocketClient;
use super::{own, prepare_projects, start};

/// The seeded task in `PROJECT` that every blocker below is attached to.
const TASK: &str = "30000000000000000000000000000000";
const FIRST_BLOCKER: &str = "50000000000000000000000000000001";
const SECOND_BLOCKER: &str = "50000000000000000000000000000002";

/// Adopt the outbox exactly as an installed database carries it, and add two
/// sibling tasks in the same project to serve as blockers.
async fn adopt_outbox_with_blockers(directory: &Path) {
    let database = Database::connect(format!("sqlite:{}", directory.join("state.db").display()))
        .await
        .unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE runs_status_events (
                cursor integer PRIMARY KEY AUTOINCREMENT,
                event_id char(32) NOT NULL UNIQUE,
                project_id char(32) NOT NULL,
                event_kind varchar(64) NOT NULL,
                payload_version integer NOT NULL CHECK (payload_version > 0),
                subject_kind varchar(64) NOT NULL,
                subject_id varchar(255) NOT NULL,
                agent_run_id varchar(255) NULL,
                automation_attempt_id char(32) NULL,
                work_item_id char(32) NULL,
                payload text NOT NULL
                    CHECK (json_valid(payload) AND json_type(payload) = 'object'),
                committed_at datetime NOT NULL DEFAULT CURRENT_TIMESTAMP
            );",
        )
        .await
        .expect("adopt the status outbox");
    for (id, sequence) in [(FIRST_BLOCKER, 2), (SECOND_BLOCKER, 3)] {
        // The prepared database already stores exact text ticket numbers.
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id,
                     module_id, state_id, state_revision, name, sequence_id, is_archived, rank,
                     description, workspace_tab_order, created_at, updated_at)
                 VALUES (?, '10000000000000000000000000000000', 'task',
                     '40000000000000000000000000000000', NULL, NULL, NULL, 0,
                     'Blocker', ?, 0, 'B', '', '[]', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);",
                [
                    id.into(),
                    ticketry_entities::TicketNumber::from(sequence).into(),
                ],
            ))
            .await
            .expect("add a blocker task");
    }
    database.close().await.unwrap();
}

/// Every WorkItem fact in the outbox, oldest first.
async fn work_item_facts(directory: &Path) -> Vec<Value> {
    let database = Database::connect(format!("sqlite:{}", directory.join("state.db").display()))
        .await
        .unwrap();
    let rows = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT event_kind, subject_kind, subject_id, work_item_id, project_id, payload
             FROM runs_status_events ORDER BY cursor",
        ))
        .await
        .expect("read the outbox");
    database.close().await.unwrap();
    rows.into_iter()
        .map(|row| {
            json!({
                "kind": row.try_get::<String>("", "event_kind").unwrap(),
                "subject_kind": row.try_get::<String>("", "subject_kind").unwrap(),
                "subject_id": row.try_get::<String>("", "subject_id").unwrap(),
                "work_item_id": row.try_get::<Option<String>>("", "work_item_id").unwrap(),
                "project_id": row.try_get::<String>("", "project_id").unwrap(),
                "payload": serde_json::from_str::<Value>(
                    &row.try_get::<String>("", "payload").unwrap()
                ).unwrap(),
            })
        })
        .collect()
}

fn compact(id: &Value) -> String {
    id.as_str().expect("an id string").replace('-', "")
}

/// The write itself must succeed; a swallowed command error would otherwise
/// look exactly like a write that forgot its fact.
fn assert_blocked_by(response: &Value, expected: &[&str]) {
    assert!(response.get("error").is_none(), "{response:#}");
    let mut blocked_by = response["blocked_by_ids"]
        .as_array()
        .unwrap_or_else(|| panic!("blocked_by_ids in {response:#}"))
        .iter()
        .map(compact)
        .collect::<Vec<_>>();
    blocked_by.sort();
    assert_eq!(blocked_by, expected, "{response:#}");
}

/// The one fact a blocker edit appends: an ordinary update of the blocked task.
fn assert_updated_fact(fact: &Value) {
    assert_eq!(fact["kind"], "work_item.changed", "{fact:#}");
    assert_eq!(fact["subject_kind"], "work_item", "{fact:#}");
    assert_eq!(compact(&fact["work_item_id"]), TASK, "{fact:#}");
    assert_eq!(
        compact(&fact["project_id"]),
        "10000000000000000000000000000000",
        "{fact:#}"
    );
    assert_eq!(fact["payload"]["changeKind"], "updated", "{fact:#}");
    assert_eq!(fact["payload"]["membershipChanged"], false, "{fact:#}");
}

#[tokio::test]
async fn set_task_blockers_and_add_task_blocker_each_publish_a_work_item_fact() {
    let directory = tempfile::tempdir().unwrap();
    prepare_projects(directory.path()).await;
    adopt_outbox_with_blockers(directory.path()).await;
    let ownership = own(directory.path());
    let runtime = start(directory.path(), &ownership).await;
    let mut client = SocketClient::connect_global(runtime.socket_path()).await;
    assert!(work_item_facts(directory.path()).await.is_empty());

    let replaced = client
        .structured(
            1,
            "set_task_blockers",
            json!({"task_id": TASK, "blocked_by_ids": [FIRST_BLOCKER]}),
        )
        .await;
    assert_blocked_by(&replaced, &[FIRST_BLOCKER]);
    let facts = work_item_facts(directory.path()).await;
    assert_eq!(
        facts.len(),
        1,
        "set_task_blockers publishes one fact: {facts:#?}"
    );
    assert_updated_fact(&facts[0]);

    let added = client
        .structured(
            2,
            "add_task_blocker",
            json!({"task_id": TASK, "blocker_task_id": SECOND_BLOCKER}),
        )
        .await;
    assert_blocked_by(&added, &[FIRST_BLOCKER, SECOND_BLOCKER]);
    let facts = work_item_facts(directory.path()).await;
    assert_eq!(
        facts.len(),
        2,
        "add_task_blocker publishes one fact: {facts:#?}"
    );
    assert_updated_fact(&facts[1]);
    assert!(
        facts[1]["payload"]["revision"].as_i64() > facts[0]["payload"]["revision"].as_i64(),
        "each edit carries the revision it wrote: {facts:#?}"
    );

    runtime.shutdown().await;
}
