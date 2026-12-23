use crate::sprint_planning_support;

use sea_orm::ConnectionTrait;
use seaography::async_graphql::Request;
use serde_json::Value;
use sprint_planning_support::{fixture, Fixture, PROJECT, SPRINT};

async fn execute(f: &Fixture, query: String) -> Value {
    let response = f.schema.execute(Request::new(query)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    response.data.into_json().unwrap()
}

async fn create(f: &Fixture, name: &str) -> Value {
    execute(f, format!(r#"mutation {{ worktrackerSprintCreateOne(data: {{ projectId: "{PROJECT}", name: "{name}" }}) {{ id name status rank }} }}"#)).await["worktrackerSprintCreateOne"].clone()
}

async fn status(f: &Fixture, id: &str, status: &str) -> Value {
    execute(f, format!(r#"mutation {{ update_sprint(id: "{id}", status: "{status}") {{ id name status rank }} }}"#)).await["update_sprint"].clone()
}

async fn sequence(f: &Fixture) -> Vec<Value> {
    execute(f, format!(r#"query {{ worktrackerSprint(filters: {{ projectId: {{ eq: "{PROJECT}" }} }}, orderBy: {{ rank: ASC, id: ASC }}) {{ nodes {{ id name status rank }} }} }}"#)).await["worktrackerSprint"]["nodes"].as_array().unwrap().clone()
}

async fn revision(f: &Fixture) -> i64 {
    execute(f, format!(r#"query {{ worktrackerProject(filters: {{ id: {{ eq: "{PROJECT}" }} }}) {{ nodes {{ stateRevision }} }} }}"#)).await["worktrackerProject"]["nodes"][0]["stateRevision"].as_i64().unwrap()
}

async fn published(f: &Fixture) -> Vec<Value> {
    let runs = ticketry_runs::RunsServices::new(f.db.clone());
    let events = runs.outbox().events();
    events
        .replay(
            &PROJECT.replace('-', ""),
            0,
            events.high_water().await.unwrap(),
            100,
        )
        .await
        .unwrap()
        .into_iter()
        .map(|event| {
            assert_eq!(event.event_kind, "sprint.changed");
            assert_eq!(event.subject_kind, "sprint");
            assert_eq!(event.payload_version, 1);
            serde_json::from_str(&event.payload).unwrap()
        })
        .collect()
}

#[tokio::test]
async fn out_of_order_start_publishes_the_committed_sequence_revision_and_retry_is_a_noop() {
    for history in [false, true] {
        let f = fixture().await;
        if history {
            status(&f, SPRINT, "active").await;
            status(&f, SPRINT, "completed").await;
            create(&f, "First planned").await;
        }
        let later = create(&f, "Later planned").await;
        let later_id = later["id"].as_str().unwrap();
        let before = revision(&f).await;
        let started = status(&f, later_id, "active").await;
        let ordered = sequence(&f).await;
        assert_eq!(started["status"], "active");
        assert_ne!(started["rank"], later["rank"]);
        assert_eq!(ordered[usize::from(history)], started);
        let facts = published(&f).await;
        assert_eq!(
            facts.len(),
            1,
            "a start that moves sequence must publish its fact"
        );
        assert_eq!(revision(&f).await, before + 1);
        assert_eq!(facts[0]["projectId"], PROJECT.replace('-', ""));
        assert_eq!(facts[0]["sprintId"], later_id.replace('-', ""));
        assert_eq!(facts[0]["changeKind"], "reordered");
        assert_eq!(facts[0]["revision"], before + 1);
        assert_eq!(facts[0]["rank"], started["rank"]);
        assert!(facts[0]["occurredAt"].as_str().is_some());

        assert_eq!(status(&f, later_id, "active").await, started);
        assert_eq!(sequence(&f).await, ordered);
        assert_eq!(revision(&f).await, before + 1);
        assert_eq!(published(&f).await, facts);
    }
}

#[tokio::test]
async fn start_publishes_duplicate_sequence_repair_even_when_the_started_rank_stays_the_same() {
    let f = fixture().await;
    f.db.execute_unprepared(&format!(
        r#"INSERT INTO worktracker_sprint
        (id, project_id, name, status, rank, created_at, updated_at) VALUES
        ('00000000000000000000000000000001', '{}', 'History', 'completed', 'V', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
        ('f0000000000000000000000000000001', '{}', 'Later', 'planned', 'V', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"#,
        PROJECT.replace('-', ""), PROJECT.replace('-', "")
    )).await.unwrap();
    let before = revision(&f).await;
    let started = status(&f, SPRINT, "active").await;
    let ordered = sequence(&f).await;
    assert_eq!(started["rank"], "V");
    assert_eq!(ordered[0]["name"], "History");
    assert_eq!(ordered[1], started);
    assert_eq!(ordered[2]["name"], "Later");
    assert!(ordered
        .windows(2)
        .all(|rows| rows[0]["rank"].as_str() < rows[1]["rank"].as_str()));
    let facts = published(&f).await;
    assert_eq!(
        facts.len(),
        1,
        "sibling rank repair must also invalidate the sequence"
    );
    assert_eq!(facts[0]["sprintId"], SPRINT.replace('-', ""));
    assert_eq!(facts[0]["rank"], started["rank"]);
    assert_eq!(facts[0]["revision"], before + 1);
    assert_eq!(revision(&f).await, before + 1);
}

#[tokio::test]
async fn same_order_start_repeated_status_and_empty_completion_publish_no_sequence_change() {
    let f = fixture().await;
    create(&f, "Next").await;
    let before = sequence(&f).await;
    let before_revision = revision(&f).await;
    for lifecycle in ["active", "active", "completed"] {
        let updated = status(&f, SPRINT, lifecycle).await;
        assert_eq!(updated["rank"], before[0]["rank"]);
        let ordered = sequence(&f).await;
        for (old, new) in before.iter().zip(ordered) {
            assert_eq!(old["id"], new["id"]);
            assert_eq!(old["rank"], new["rank"]);
        }
        assert_eq!(revision(&f).await, before_revision);
        assert!(published(&f).await.is_empty());
    }
}

#[tokio::test]
async fn rejected_or_unpublishable_starts_roll_back_sequence_revision_and_fact() {
    for rejection in ["active sprint", "invalid name", "unavailable outbox"] {
        let f = fixture().await;
        let later = create(&f, "Later").await;
        if rejection == "active sprint" {
            status(&f, SPRINT, "active").await;
        }
        if rejection == "unavailable outbox" {
            f.db.execute_unprepared(
                "CREATE TRIGGER reject_sprint_fact BEFORE INSERT ON runs_status_events
                WHEN NEW.event_kind = 'sprint.changed'
                BEGIN SELECT RAISE(ABORT, 'sprint fact unavailable'); END;",
            )
            .await
            .unwrap();
        }
        let before = sequence(&f).await;
        let before_revision = revision(&f).await;
        let invalid_name = if rejection == "invalid name" {
            ", name: \"\""
        } else {
            ""
        };
        let result = f.schema.execute(Request::new(format!(
            r#"mutation {{ update_sprint(id: "{}", status: "active"{invalid_name}) {{ id status rank }} }}"#,
            later["id"].as_str().unwrap()
        ))).await;
        assert!(
            !result.errors.is_empty(),
            "{rejection} must reject the start"
        );
        assert_eq!(sequence(&f).await, before, "{rejection}");
        assert_eq!(revision(&f).await, before_revision, "{rejection}");
        assert!(published(&f).await.is_empty(), "{rejection}");
    }
}
