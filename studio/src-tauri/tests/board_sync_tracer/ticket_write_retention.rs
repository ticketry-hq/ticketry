//! Ticket writes leave the journal only when History cannot change.

use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::{
    baseline,
    board_people::set_prompt,
    edit,
    join::join,
    join_fence::{rounds, status},
    ticket_history::history,
    BoardBackend,
};

/// A ticket on a board shared between two Macs, and the sharing person.
async fn shared_pair() -> (BoardBackend, BoardBackend, String, String) {
    let (board, ticket, _) = baseline().await;
    let person = activate_board_sharing(
        board.database(),
        "Desk Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let peer = BoardBackend::start(1_000).await;
    join(&board, &peer, &person).await;
    rounds(&board, &peer, 2).await;
    (board, peer, ticket, person)
}

async fn ticket_writes(board: &BoardBackend, ticket: &str) -> i64 {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS held FROM board_sync_changes
             WHERE table_name = 'worktracker_issue' AND row_id = ? AND present = 1",
            [ticket.replace('-', "").into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "held")
        .unwrap()
}

#[tokio::test]
async fn superseded_ticket_edits_are_reclaimed_without_changing_history() {
    let (desk, peer, ticket, _) = shared_pair().await;
    for number in 1..=50 {
        edit(&desk, &ticket, Some(&format!("Title {number:02}")), None).await;
    }
    let lines = history(&desk, &ticket).await;
    let before = (ticket_writes(&desk, &ticket).await, status(&desk).await.held_changes);
    assert!(before.0 >= 50, "nothing goes before the peer has the edits: {before:?}");

    set_prompt(&desk, "Written after the edits").await;
    rounds(&desk, &peer, 6).await;
    let after = ticket_writes(&desk, &ticket).await;
    assert!(after < 5, "sequential edits are singleton episodes: {after}");
    assert!(status(&desk).await.held_changes < before.1);
    assert!(ticket_writes(&peer, &ticket).await < 5);
    assert_eq!(history(&desk, &ticket).await, lines);
    assert_eq!(history(&peer, &ticket).await, lines);
}

#[tokio::test]
async fn a_conflict_episode_keeps_its_writes_and_history() {
    let (desk, peer, ticket, person) = shared_pair().await;
    edit(&desk, &ticket, Some("Desk title"), None).await;
    edit(&peer, &ticket, Some("Peer title"), None).await;
    rounds(&desk, &peer, 2).await;
    let conflict = history(&desk, &ticket).await;
    assert_eq!(conflict.len(), 1, "{conflict:?}");
    assert_eq!(conflict[0]["kind"], "settlement");
    for number in 1..=5 {
        edit(&desk, &ticket, Some(&format!("Later title {number}")), None).await;
    }
    set_prompt(&desk, "Written after the edits").await;
    rounds(&desk, &peer, 6).await;
    assert!(
        ticket_writes(&desk, &ticket).await >= 2,
        "both writes of the concurrent episode stay"
    );

    let late = BoardBackend::start(2_000).await;
    join(&desk, &late, &person).await;
    rounds(&desk, &late, 2).await;
    let lines = history(&desk, &ticket).await;
    assert!(lines.iter().any(|line| line["kind"] == "settlement"), "{lines:?}");
    assert_eq!(lines, history(&peer, &ticket).await);
    assert_eq!(lines, history(&late, &ticket).await);

    edit(&late, &ticket, Some("Late title"), None).await;
    rounds(&desk, &late, 2).await;
    rounds(&desk, &peer, 2).await;
    let lines = history(&desk, &ticket).await;
    assert!(lines.iter().any(|line| line["kind"] == "settlement"), "{lines:?}");
    assert_eq!(lines, history(&peer, &ticket).await);
    assert_eq!(lines, history(&late, &ticket).await);
}
