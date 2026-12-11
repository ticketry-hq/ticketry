use std::str::FromStr;

use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement, Value,
};
use ticketry_entities::TicketNumber;

use super::*;

/// The legacy declaration as Django created it.
const LEGACY_INTEGER_COLUMN: &str =
    "\"sequence_id\" integer unsigned NOT NULL CHECK (\"sequence_id\" >= 0)";

async fn fixture(sequence_column: &str) -> DatabaseConnection {
    let mut options = ConnectOptions::new("sqlite::memory:");
    options.max_connections(1).min_connections(1);
    let database = Database::connect(options).await.expect("open fixture");
    database
        .execute_unprepared(&format!(
            "CREATE TABLE worktracker_issue (
                 id varchar(32) NOT NULL PRIMARY KEY,
                 project_id varchar(32) NOT NULL,
                 {sequence_column}
             );
             CREATE UNIQUE INDEX worktracker_issue_project_id_sequence_id_55f38730_uniq
               ON worktracker_issue(project_id, sequence_id);"
        ))
        .await
        .expect("legacy issue table");
    database
}

async fn insert(database: &DatabaseConnection, id: &str, project: &str, number: Value) {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO worktracker_issue (id, project_id, sequence_id) VALUES (?, ?, ?)",
            [id.into(), project.into(), number],
        ))
        .await
        .expect("insert issue");
}

async fn numbers(database: &DatabaseConnection) -> Vec<(String, String, String)> {
    database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT id, typeof(sequence_id) AS kind, sequence_id FROM worktracker_issue ORDER BY id",
        ))
        .await
        .expect("read numbers")
        .into_iter()
        .map(|row| {
            (
                row.try_get("", "id").unwrap(),
                row.try_get("", "kind").unwrap(),
                row.try_get("", "sequence_id").unwrap(),
            )
        })
        .collect()
}

async fn schema(database: &DatabaseConnection) -> String {
    database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY type, name".to_owned(),
        ))
        .await
        .expect("read the migrated SQLite schema")
        .into_iter()
        .map(|row| format!("{};\n", row.try_get::<String>("", "sql").unwrap()))
        .collect()
}

fn encoded(decimal: &str) -> String {
    match Value::from(TicketNumber::from_str(decimal).expect("decimal")) {
        Value::String(Some(text)) => text.to_string(),
        other => panic!("ticket numbers persist as text, not {other:?}"),
    }
}

fn row(id: &str, number: &str) -> (String, String, String) {
    (id.to_owned(), "text".to_owned(), number.to_owned())
}

#[tokio::test]
async fn a_mixed_table_encodes_only_the_legacy_integers() {
    let database = fixture(LEGACY_INTEGER_COLUMN).await;
    insert(&database, "a", "p1", 1.into()).await;
    insert(&database, "b", "p1", 21.into()).await;
    // A TicketNumber writer that ran before 0072 left text in the integer column.
    insert(&database, "c", "p2", encoded("21").into()).await;
    insert(&database, "d", "p2", encoded("12345678901").into()).await;

    install(&database).await.expect("first install");

    assert_eq!(
        numbers(&database).await,
        vec![
            row("a", "0000000001:1"),
            row("b", "0000000002:21"),
            row("c", "0000000002:21"),
            row("d", "0000000011:12345678901"),
        ]
    );
}

#[tokio::test]
async fn running_the_migration_twice_changes_nothing() {
    let database = fixture(LEGACY_INTEGER_COLUMN).await;
    insert(&database, "a", "p1", 7.into()).await;
    insert(&database, "b", "p2", encoded("9").into()).await;

    install(&database).await.expect("first install");
    let giant = "9223372036854775808000001";
    insert(&database, "c", "p1", encoded(giant).into()).await;
    database
        .execute_unprepared(
            "INSERT INTO board_number_ranges VALUES ('p1', 1, 200, 'desk', 8);
             INSERT INTO board_number_overflow_cursors VALUES ('p1', '9223372036854775808000002');",
        )
        .await
        .expect("persist number ownership progress between installs");
    let first = numbers(&database).await;
    let first_schema = schema(&database).await;
    install(&database).await.expect("second install");

    assert_eq!(
        first,
        vec![
            row("a", &encoded("7")),
            row("b", &encoded("9")),
            row("c", &encoded(giant)),
        ]
    );
    assert_eq!(numbers(&database).await, first);
    assert_eq!(schema(&database).await, first_schema);
    assert_eq!(first_schema, include_str!("ticket_number_schema.sql"));

    let counters = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT r.next_number AS ordinary, c.next_number AS overflow
             FROM board_number_ranges r JOIN board_number_overflow_cursors c USING (project_id)
             WHERE r.project_id = 'p1' AND r.first_number = 1 AND r.owner_mac = 'desk'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .expect("both issuance cursors survive the rerun");
    assert_eq!(counters.try_get::<i32>("", "ordinary").unwrap(), 8);
    assert_eq!(
        counters.try_get::<String>("", "overflow").unwrap(),
        "9223372036854775808000002"
    );

    for (write, error) in [
        (
            "UPDATE worktracker_issue SET sequence_id = '0000000001:8' WHERE id = 'a'",
            "an issued ticket number is immutable",
        ),
        (
            "INSERT INTO worktracker_issue VALUES ('duplicate','p1','0000000001:7')",
            "UNIQUE constraint failed",
        ),
    ] {
        let rejected = database.execute_unprepared(write).await.unwrap_err();
        assert!(rejected.to_string().contains(error), "{rejected}");
    }
    insert(&database, "d", "p2", encoded("7").into()).await;
}

#[tokio::test]
async fn bare_digit_text_is_encoded_exactly_as_a_ticket_number() {
    // A non-integer declaration keeps digit text as text instead of converting it.
    let database = fixture("sequence_id varchar(32) NOT NULL").await;
    insert(&database, "a", "p1", "007".into()).await;
    insert(&database, "b", "p1", "0".into()).await;
    insert(&database, "c", "p1", encoded("8").into()).await;

    install(&database).await.expect("install");

    assert_eq!(
        numbers(&database).await,
        vec![
            row("a", &encoded("007")),
            row("b", &encoded("0")),
            row("c", &encoded("8")),
        ]
    );
}

#[tokio::test]
async fn a_trigger_reading_the_number_still_works_after_the_conversion() {
    let database = fixture(LEGACY_INTEGER_COLUMN).await;
    database
        .execute_unprepared(
            "CREATE TABLE number_log (number TEXT NOT NULL);
             CREATE TRIGGER number_log_insert AFTER INSERT ON worktracker_issue
             BEGIN INSERT INTO number_log VALUES (NEW.\"sequence_id\"); END;",
        )
        .await
        .expect("dependent trigger");
    insert(&database, "a", "p1", 3.into()).await;

    install(&database).await.expect("install");
    insert(&database, "b", "p1", encoded("4").into()).await;

    let logged: Vec<String> = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT number FROM number_log ORDER BY rowid",
        ))
        .await
        .expect("read log")
        .into_iter()
        .map(|row| row.try_get("", "number").unwrap())
        .collect();
    assert_eq!(logged, vec!["3".to_owned(), encoded("4")]);
}
