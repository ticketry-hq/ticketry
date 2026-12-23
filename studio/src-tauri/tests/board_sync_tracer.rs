//! CDN-3668: replication observed through public GraphQL and the status feed.

#[path = "common/board_backend/mod.rs"]
mod board_backend;

use board_backend::{BoardBackend, BoardLink};
use serde_json::{json, Value};

async fn baseline() -> (BoardBackend, String, String) {
    let left = BoardBackend::start(2_000).await;
    let catalogue = left
        .graphql(
            "{ worktrackerProject { nodes { id } } worktrackerIssuetype { nodes { id level } } }",
            json!({}),
        )
        .await;
    assert!(catalogue["errors"].is_null(), "{catalogue}");
    let project = catalogue["data"]["worktrackerProject"]["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = catalogue["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|kind| kind["level"] == "module")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    let created = left.graphql(
        "mutation($project:String!,$kind:String!){ create_work_item(project_id:$project,issue_type_id:$kind,name:\"Original\",description:\"Original description\"){id} }",
        json!({"project":project,"kind":kind}),
    ).await;
    assert!(created["errors"].is_null(), "{created}");
    let id = created["data"]["create_work_item"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (left, id, project)
}

async fn pair() -> (BoardBackend, BoardBackend, String, String) {
    let (left, id, project) = baseline().await;
    // Test pairing supplies a common starting board. Product join is a later
    // delivery step; no test reaches into stamps, capture or the applier.
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    (left, right, id, project)
}

async fn edit(board: &BoardBackend, id: &str, name: Option<&str>, description: Option<&str>) {
    let response = board.graphql(
        "mutation($id:String!,$name:String,$description:String){ update_work_item(id:$id,name:$name,description:$description){id name description stateRevision} }",
        json!({"id":id,"name":name,"description":description}),
    ).await;
    assert!(response["errors"].is_null(), "{response}");
}

async fn read(board: &BoardBackend, id: &str) -> Value {
    let response = board
        .graphql(
            "{ worktrackerIssue { nodes { id name description stateRevision } } }",
            json!({}),
        )
        .await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"]["worktrackerIssue"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
        .clone()
}

/// One bounded sync exchange, in memory or over fake T3 Code (`link_choice`).
async fn sync(left: &BoardBackend, right: &BoardBackend, link: &mut BoardLink) {
    let mut opened = link_choice::open(left, right, link).await;
    let left_events = left.events();
    let right_events = right.events();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::try_join!(
            ticketry_board_sync::synchronize(
                left.database(),
                &left_events,
                right.mac_id(),
                &mut opened.left
            ),
            ticketry_board_sync::synchronize(
                right.database(),
                &right_events,
                left.mac_id(),
                &mut opened.right
            ),
        )
        .unwrap();
    })
    .await
    .expect("both boards finish a bounded sync exchange");
    opened.close().await;
}

#[path = "board_sync_tracer/link_choice.rs"]
mod link_choice;

/// The transport a tracer case's boards synchronize over.
#[derive(Clone, Copy)]
enum LinkKind {
    /// In-memory streams between boards paired from one snapshot.
    Memory,
    /// Boards joined through two linked fake T3 Code servers, dialling the
    /// Preview tunnel for every sync.
    FakeT3,
}

enum TracerLink {
    Memory(BoardLink),
    FakeT3(t3_transport::T3Link),
}

impl TracerLink {
    async fn sync(&mut self, left: &BoardBackend, right: &BoardBackend) {
        match self {
            Self::Memory(link) => sync(left, right, link).await,
            Self::FakeT3(link) => link.sync(left, right).await,
        }
    }
}

async fn pair_over(kind: LinkKind) -> (BoardBackend, BoardBackend, String, String, TracerLink) {
    match kind {
        LinkKind::Memory => {
            let (left, right, id, project) = pair().await;
            let link = TracerLink::Memory(BoardLink::new());
            (left, right, id, project, link)
        }
        LinkKind::FakeT3 => {
            let (left, right, id, project, link) = t3_transport::pair_over_fake_t3().await;
            (left, right, id, project, TracerLink::FakeT3(link))
        }
    }
}

#[tokio::test]
async fn offline_field_edits_merge_and_publish_the_ordinary_status_fact() {
    offline_field_edits_merge(LinkKind::Memory).await;
}

#[tokio::test]
async fn offline_field_edits_merge_over_fake_t3_code() {
    offline_field_edits_merge(LinkKind::FakeT3).await;
}

async fn offline_field_edits_merge(kind: LinkKind) {
    let (left, right, id, project, mut link) = pair_over(kind).await;
    let mut feed = right.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");
    edit(&left, &id, Some("Left name"), None).await;
    edit(&right, &id, None, Some("Right description")).await;
    let local = feed.next().await;
    assert_eq!(local["event_kind"], "work_item.changed");
    link.sync(&left, &right).await;
    let remote = feed.next().await;
    assert_eq!(remote["event_kind"], "work_item.changed");
    assert_eq!(
        uuid::Uuid::parse_str(remote["work_item_id"].as_str().unwrap()).unwrap(),
        uuid::Uuid::parse_str(&id).unwrap()
    );
    assert!(
        remote["payload"]["revision"].as_i64().unwrap()
            > local["payload"]["revision"].as_i64().unwrap()
    );
    for board in [&left, &right] {
        let row = read(board, &id).await;
        assert_eq!(row["name"], "Left name");
        assert_eq!(row["description"], "Right description");
    }
    // Relaying a received change must not recapture it as a new local write.
    let before = (read(&left, &id).await, read(&right, &id).await);
    for _ in 0..3 {
        link.sync(&left, &right).await;
    }
    assert_eq!(read(&left, &id).await, before.0);
    assert_eq!(read(&right, &id).await, before.1);
}

#[tokio::test]
async fn later_field_wins_and_an_observed_edit_wins_with_a_slower_wall_clock() {
    later_field_wins(LinkKind::Memory).await;
}

#[tokio::test]
async fn later_field_wins_over_fake_t3_code() {
    later_field_wins(LinkKind::FakeT3).await;
}

async fn later_field_wins(kind: LinkKind) {
    let (left, right, id, _, mut link) = pair_over(kind).await;
    edit(&left, &id, Some("Earlier"), None).await;
    right.set_clock_millis(4_000).await;
    edit(&right, &id, Some("Later"), None).await;
    link.sync(&left, &right).await;
    assert_eq!(read(&left, &id).await["name"], "Later");
    assert_eq!(read(&right, &id).await["name"], "Later");
    left.set_clock_millis(1).await;
    edit(&left, &id, Some("After seeing later"), None).await;
    link.sync(&left, &right).await;
    assert_eq!(read(&left, &id).await["name"], "After seeing later");
    assert_eq!(read(&right, &id).await["name"], "After seeing later");
}

#[tokio::test]
async fn tied_clocks_use_mac_identity_and_changes_survive_a_restart_apart() {
    tied_clocks_and_restart(LinkKind::Memory).await;
}

#[tokio::test]
async fn tied_clocks_and_a_restart_over_fake_t3_code() {
    tied_clocks_and_restart(LinkKind::FakeT3).await;
}

async fn tied_clocks_and_restart(kind: LinkKind) {
    let (mut left, mut right, id, _, mut link) = pair_over(kind).await;
    left.set_clock_millis(3_000).await;
    right.set_clock_millis(3_000).await;
    edit(&left, &id, Some("Left"), None).await;
    edit(&right, &id, Some("Right"), None).await;
    let expected = if left.mac_id() > right.mac_id() {
        "Left"
    } else {
        "Right"
    };
    left.restart().await;
    right.restart().await;
    link.sync(&left, &right).await;
    assert_eq!(read(&left, &id).await["name"], expected);
    assert_eq!(read(&right, &id).await["name"], expected);
    // Trigger capture itself remains installed after reopening the profile.
    edit(&left, &id, None, Some("After restart")).await;
    link.sync(&left, &right).await;
    assert_eq!(read(&right, &id).await["description"], "After restart");
}

#[path = "board_sync_tracer/whole_board.rs"]
mod whole_board;

#[path = "board_sync_tracer/ticket_history.rs"]
mod ticket_history;

#[path = "board_sync_tracer/state_moves.rs"]
mod state_moves;

#[path = "board_sync_tracer/relationships.rs"]
mod relationships;

#[path = "board_sync_tracer/board_people.rs"]
mod board_people;
#[path = "board_sync_tracer/journal_retention.rs"]
mod journal_retention;

#[path = "board_sync_tracer/join_fence.rs"]
mod join_fence;
#[path = "board_sync_tracer/departure_barrier.rs"]
mod departure_barrier;
#[path = "board_sync_tracer/tombstone_retention.rs"]
mod tombstone_retention;

#[path = "board_sync_tracer/ticket_write_retention.rs"]
mod ticket_write_retention;

#[path = "board_sync_tracer/activation.rs"]
mod activation;

#[path = "board_sync_tracer/join.rs"]
mod join;
#[path = "board_sync_tracer/join_refusals.rs"]
mod join_refusals;
#[path = "board_sync_tracer/join_replacement.rs"]
mod join_replacement;
#[path = "board_sync_tracer/join_resume.rs"]
mod join_resume;

#[path = "board_sync_tracer/join_identity.rs"]
mod join_identity;

#[path = "board_sync_tracer/chat_move_receipts.rs"]
mod chat_move_receipts;
#[path = "board_sync_tracer/fresh_chat_move_role.rs"]
mod fresh_chat_move_role;

#[path = "board_sync_tracer/attachments.rs"]
mod attachments;

#[path = "board_sync_tracer/design_files.rs"]
mod design_files;

#[path = "board_sync_tracer/wire_guard.rs"]
mod wire_guard;
#[path = "board_sync_tracer/workspace_link.rs"]
mod workspace_link;
#[path = "board_sync_tracer/preview_keepalive.rs"]
mod preview_keepalive;

#[path = "board_sync_tracer/reorder.rs"]
mod reorder;

#[path = "board_sync_tracer/launch_choices.rs"]
mod launch_choices;
#[path = "board_sync_tracer/resume_point.rs"]
mod resume_point;

#[path = "board_sync_tracer/status_facts.rs"]
mod status_facts;

#[path = "board_sync_tracer/ticket_delete.rs"]
mod ticket_delete;
#[path = "board_sync_tracer/ticket_delete_dependents.rs"]
mod ticket_delete_dependents;
#[path = "board_sync_tracer/ticket_delete_design_files.rs"]
mod ticket_delete_design_files;

#[path = "board_sync_tracer/launch_consent.rs"]
mod launch_consent;

#[path = "board_sync_tracer/membership.rs"]
mod membership;

#[path = "board_sync_tracer/t3_transport.rs"]
mod t3_transport;

#[path = "board_sync_tracer/offline_archive.rs"]
mod offline_archive;

#[path = "board_sync_tracer/removal_numbering.rs"]
mod removal_numbering;
