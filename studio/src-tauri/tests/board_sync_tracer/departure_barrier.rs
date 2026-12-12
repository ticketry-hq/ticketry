//! Admission keeps an unenrolled Mac from using a removed source, and the
//! departure barrier keeps a removed Mac's relayed edits meeting the journal.

use ticketry_board_sync::JournalWaitReason;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, prepare_board_join_offer, remove_board_mac,
};

use super::{
    baseline,
    board_people::set_prompt,
    edit,
    join::{attempt_join, join},
    join_fence::{exchange, rounds, status},
    read,
    relationships::{task, task_type},
    sync,
    ticket_delete::{add_tag, delete, read as find, tags},
    ticket_history::history,
    BoardBackend, BoardLink,
};

#[tokio::test]
async fn a_mac_that_joined_through_a_removed_mac_is_refused() {
    let (home, ticket, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let removed = BoardBackend::start(1_000).await;
    join(&home, &removed, &person).await;
    rounds(&home, &removed, 2).await;
    let joining = BoardBackend::start(1_500).await;
    let offer = prepare_board_join_offer(removed.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    assert!(remove_board_mac(home.database(), removed.mac_id())
        .await
        .unwrap());

    attempt_join(&removed, &joining, &offer.snapshot, &offer.numbers, person)
        .await
        .unwrap();
    rounds(&removed, &joining, 2).await;
    assert!(status(&joining).await.join.unwrap().completed);
    edit(
        &joining,
        &ticket,
        Some("An edit through the removed Mac"),
        None,
    )
    .await;

    let before = status(&home).await;
    let (home_result, _) = exchange(&home, &joining).await;
    assert!(home_result
        .unwrap_err()
        .to_string()
        .contains("joined through a removed Mac"));
    assert_eq!(status(&home).await, before);
    assert_eq!(read(&home, &ticket).await["name"], "Original");
}

// Protocol liveness: a source that left can never finish the join, so it
// greets its unenrolled joiner with `join_lapsed` before refusing. Otherwise
// the joiner would stay confined to a Mac that has left and
// `leave_after_lapsed_join` would never run.
#[tokio::test]
async fn a_joiner_whose_source_left_before_enrollment_is_not_stranded() {
    let (home, _, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let source = BoardBackend::start(1_000).await;
    join(&home, &source, &person).await;
    rounds(&home, &source, 2).await;
    let joining = BoardBackend::start(1_500).await;
    join(&source, &joining, &person).await;
    assert!(ticketry_work_management::leave_board(source.database())
        .await
        .unwrap());
    source
        .set_clock_millis(1_000 + 8 * 24 * 60 * 60 * 1_000)
        .await;

    let (_, from_source) = exchange(&source, &joining).await;
    assert!(from_source.is_err());
    let (_, from_home) = exchange(&home, &joining).await;
    let from_home = from_home.unwrap_err().to_string();
    let join = status(&joining).await.join.unwrap();
    assert!(
        join.lapsed && from_home.contains("This join expired. Join the board again."),
        "joiner is stranded behind a departed source: {join:?}; {from_home}"
    );
}

// The same liveness one hop further: a Mac that installed an offer from a
// joiner that never finished learns the lapse once that joiner has left.
#[tokio::test]
async fn a_mac_that_joined_through_an_unfinished_joiner_learns_when_that_join_lapses() {
    let (home, _, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let source = BoardBackend::start(1_000).await;
    join(&home, &source, &person).await;
    rounds(&home, &source, 2).await;
    let joining = BoardBackend::start(1_500).await;
    join(&source, &joining, &person).await;
    let chained = BoardBackend::start(2_000).await;
    join(&joining, &chained, &person).await;
    assert!(!status(&joining).await.join.unwrap().completed);

    source
        .set_clock_millis(1_000 + 8 * 24 * 60 * 60 * 1_000)
        .await;
    let (_, from_source) = exchange(&source, &joining).await;
    assert!(from_source.is_err());
    assert!(status(&joining).await.join.unwrap().lapsed);
    ticketry_work_management::leave_after_lapsed_join(joining.database())
        .await
        .unwrap();
    assert!(
        ticketry_settings::has_departed(joining.database(), joining.mac_id())
            .await
            .unwrap()
    );

    let (_, from_joining) = exchange(&joining, &chained).await;
    assert!(from_joining
        .unwrap_err()
        .to_string()
        .contains("This join expired. Join the board again."));
    assert!(status(&chained).await.join.unwrap().lapsed);
}

// D deletes while R is offline. R labels the ticket and reaches only Q,
// behind 130 of Q's own edits, and then D removes R. The first D-Q round
// stops before R's label. Q has acknowledged the delete, so without the
// barrier D's floor would rise to Q's bound and release what R's label still
// has to meet. The barrier holds R's frozen bound until Q has the removal and
// D has drained Q past it.
#[tokio::test]
async fn a_removed_macs_late_relay_still_meets_the_tombstone() {
    let (deleting, module, project) = baseline().await;
    let kind = task_type(&deleting, &project).await;
    let ticket = task(&deleting, &module, &project, &kind["id"], "Tagged task").await;
    let ticket = ticket.as_str().unwrap().to_owned();
    add_tag(&deleting, &ticket, "existing").await;
    let person = activate_board_sharing(
        deleting.database(),
        "Deleting Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let relay = BoardBackend::start(1_000).await;
    join(&deleting, &relay, &person).await;
    rounds(&deleting, &relay, 2).await;
    let removed = BoardBackend::start(1_500).await;
    join(&deleting, &removed, &person).await;
    rounds(&deleting, &removed, 2).await;
    rounds(&deleting, &relay, 2).await;

    delete(&deleting, &ticket).await;
    set_prompt(&deleting, "Superseded while a Mac is away").await;
    set_prompt(&deleting, "Current prompt").await;
    rounds(&deleting, &relay, 4).await;
    assert!(find(&relay, &ticket).await.is_none());
    let waiting = status(&deleting).await.waiting_on;
    assert!(
        !waiting.iter().any(|wait| wait.mac_id == relay.mac_id()),
        "the relay's bound covers the delete: {waiting:?}"
    );

    for edit_number in 1..=130 {
        edit(
            &relay,
            &module,
            Some(&format!("Relay edit {edit_number:03}")),
            None,
        )
        .await;
    }
    add_tag(&removed, &ticket, "late").await;
    let mut late_link = BoardLink::new();
    for _ in 0..8 {
        sync(&relay, &removed, &mut late_link).await;
        if tags(&relay, &ticket).await == ["existing", "late"] {
            break;
        }
    }
    assert_eq!(tags(&relay, &ticket).await, ["existing", "late"]);
    assert!(remove_board_mac(deleting.database(), removed.mac_id())
        .await
        .unwrap());

    // An incoming edit can advance the relay's frontier and release a
    // previously acknowledged row. Only the suffix above the removed
    // Mac's frozen bound is protected by this barrier.
    let bound = retained_bound(&deleting, removed.mac_id()).await;
    let held = protected_changes(&deleting, bound).await;
    rounds(&deleting, &relay, 1).await;
    assert!(
        find(&deleting, &ticket).await.is_none(),
        "the first round stops before the removed Mac's label"
    );
    let name = read(&deleting, &module).await["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let applied: i64 = name.strip_prefix("Relay edit ").unwrap().parse().unwrap();
    assert!(applied < 130, "{name}");
    let first = status(&deleting).await;
    assert!(
        first.waiting_on.iter().any(|wait| {
            wait.mac_id == removed.mac_id() && wait.reason == JournalWaitReason::Departing
        }),
        "{first:?}"
    );
    let protected = protected_changes(&deleting, bound).await;
    assert!(
        protected.starts_with(&held),
        "lost a protected change: {held:?} -> {protected:?}"
    );
    assert!(protected.len() >= held.len() + applied as usize);
    assert_eq!(retained_bound(&deleting, removed.mac_id()).await, bound);
    assert!(
        holds_prompt(&deleting, "Superseded while a Mac is away").await,
        "the removed Mac's frozen bound holds the superseded prompt"
    );

    rounds(&deleting, &relay, 4).await;
    assert_eq!(tags(&deleting, &ticket).await, ["existing", "late"]);
    let lines = history(&deleting, &ticket).await;
    assert_eq!(lines, history(&relay, &ticket).await);
    assert!(lines.iter().any(|line| line["field"] == "delete"));
    let settled = status(&deleting).await;
    assert!(
        !settled
            .waiting_on
            .iter()
            .any(|wait| wait.reason == JournalWaitReason::Departing),
        "the barrier passes once the relay has drained past the removal: {settled:?}"
    );
}

async fn retained_bound(board: &BoardBackend, peer: &str) -> i64 {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT retained_bound FROM board_sync_peer_acks WHERE peer_id = ?",
            [peer.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "retained_bound")
        .unwrap()
}

async fn protected_changes(board: &BoardBackend, bound: i64) -> Vec<String> {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    board
        .database()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT change_id FROM board_sync_changes WHERE sequence > ? ORDER BY sequence",
            [bound.into()],
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get("", "change_id").unwrap())
        .collect()
}

/// Whether the journal still holds the Person preference write that set this prompt.
async fn holds_prompt(board: &BoardBackend, prompt: &str) -> bool {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_changes WHERE row_json LIKE ?",
            [format!("%{prompt}%").into()],
        ))
        .await
        .unwrap()
        .is_some()
}
