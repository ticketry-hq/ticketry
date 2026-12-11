//! Acknowledged tombstones leave the journal, and the cursor rules that let
//! every Mac see that its peers drained them.

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::json;
use ticketry_board_sync::JournalWaitReason;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, prepare_board_join_offer, JoinBoardRequest,
};

use super::{
    baseline,
    board_people::set_prompt,
    edit,
    join::join,
    join_fence::{rounds, status},
    relationships::{task, task_type},
    ticket_delete::{delete, read},
    ticket_history::history,
    wire_guard::{receive, send},
    BoardBackend,
};

/// A shared board with one ticket per name, and the person who shares it.
async fn shared_tickets(names: &[String]) -> (BoardBackend, Vec<String>, String) {
    let (board, module, project) = baseline().await;
    let kind = task_type(&board, &project).await;
    let mut tickets = Vec::new();
    for name in names {
        let ticket = task(&board, &module, &project, &kind["id"], name).await;
        tickets.push(ticket.as_str().unwrap().to_owned());
    }
    let person = activate_board_sharing(
        board.database(),
        "Deleting Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    (board, tickets, person)
}

#[tokio::test]
async fn an_acknowledged_tombstone_is_released_on_both_macs() {
    let (mut deleting, tickets, person) = shared_tickets(&["Deleted task".into()]).await;
    let ticket = &tickets[0];
    let peer = BoardBackend::start(1_000).await;
    join(&deleting, &peer, &person).await;
    rounds(&deleting, &peer, 2).await;
    delete(&deleting, ticket).await;
    assert_eq!(status(&deleting).await.held_tombstones, 1);
    // A Mac's newest change stays at its frontier so later copies of it are
    // still recognized. Any later edit moves the frontier past the delete.
    set_prompt(&deleting, "Written after the delete").await;
    rounds(&deleting, &peer, 6).await;
    assert!(read(&peer, ticket).await.is_none());
    assert_eq!(status(&deleting).await.held_tombstones, 0);
    assert_eq!(status(&peer).await.held_tombstones, 0);

    deleting.restart().await;
    rounds(&deleting, &peer, 2).await;
    assert!(read(&deleting, ticket).await.is_none());
    assert!(read(&peer, ticket).await.is_none());
}

#[tokio::test]
async fn the_tombstone_waits_for_a_late_joiner_then_goes() {
    let (deleting, tickets, person) = shared_tickets(&["Deleted task".into()]).await;
    let ticket = &tickets[0];
    let peer = BoardBackend::start(1_000).await;
    join(&deleting, &peer, &person).await;
    rounds(&deleting, &peer, 2).await;
    let joining = BoardBackend::start(2_000).await;
    let offer = prepare_board_join_offer(peer.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    delete(&deleting, ticket).await;
    set_prompt(&deleting, "Written after the delete").await;
    rounds(&deleting, &peer, 6).await;
    assert!(read(&peer, ticket).await.is_none());
    let held = status(&deleting).await;
    assert_eq!(held.held_tombstones, 1, "the offer fences the peer: {held:?}");

    join_shared_board(
        joining.database(),
        JoinBoardRequest {
            data_directory: joining.data_directory(),
            joining_mac_id: joining.mac_id(),
            authenticated_peer: peer.mac_id(),
            snapshot: &offer.snapshot,
            numbers: &offer.numbers,
            mac_name: "Joining Mac",
            person: BoardPersonChoice::Existing(person),
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
        },
    )
    .await
    .unwrap();
    rounds(&peer, &joining, 2).await;
    for _ in 0..3 {
        rounds(&deleting, &peer, 2).await;
        rounds(&peer, &joining, 2).await;
        rounds(&deleting, &joining, 2).await;
    }
    for board in [&deleting, &peer, &joining] {
        assert!(read(board, ticket).await.is_none());
        let status = status(board).await;
        assert_eq!(status.held_tombstones, 0, "{}: {status:?}", board.mac_id());
    }
    let lines = history(&deleting, ticket).await;
    assert_eq!(lines, history(&peer, ticket).await);
    assert_eq!(lines, history(&joining, ticket).await);
}

#[tokio::test]
async fn a_relayed_copy_of_a_reclaimed_delete_cannot_remove_a_kept_ticket() {
    let (source, tickets, person) = shared_tickets(&["Edited while apart".into()]).await;
    let ticket = &tickets[0];
    let editor = BoardBackend::start(1_000).await;
    let relay = BoardBackend::start(1_500).await;
    for peer in [&editor, &relay] {
        join(&source, peer, &person).await;
        rounds(&source, peer, 2).await;
    }

    delete(&source, ticket).await;
    edit(&editor, ticket, Some("Kept title"), None).await;
    set_prompt(&source, "Authored after the delete").await;
    set_prompt(&editor, "Authored after the edit").await;
    for _ in 0..4 {
        rounds(&source, &editor, 1).await;
        rounds(&source, &relay, 1).await;
    }
    assert_eq!(status(&source).await.held_tombstones, 0);
    // The relay received both changes but never drained its link to the editor.
    assert_eq!(status(&relay).await.held_tombstones, 1);
    let expected = read(&source, ticket).await.unwrap();
    assert_eq!(expected["name"], "Kept title");
    let lines = history(&source, ticket).await;
    assert!(lines.iter().any(|line| line["field"] == "delete"));
    let retained_edit = source
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_changes
             WHERE table_name = 'worktracker_issue' AND row_id = ? AND mac_id = ? AND present = 1",
            [ticket.replace('-', "").into(), editor.mac_id().into()],
        ))
        .await
        .unwrap();
    assert!(
        retained_edit.is_none(),
        "the source reclaimed the concurrent edit"
    );

    let late = BoardBackend::start(2_500).await;
    join(&source, &late, &person).await;
    rounds(&source, &late, 2).await;
    assert_eq!(status(&late).await.held_tombstones, 0);
    assert_eq!(read(&late, ticket).await.as_ref(), Some(&expected));
    rounds(&relay, &late, 1).await;

    let received_delete = relay
        .database()
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT sequence FROM board_sync_changes
             WHERE table_name = 'worktracker_issue' AND present = 0",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "sequence")
        .unwrap();
    let drained = late
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_peers WHERE peer_id = ? AND received_through >= ?",
            [relay.mac_id().into(), received_delete.into()],
        ))
        .await
        .unwrap();
    assert!(drained.is_some(), "the joiner received the relay's delete");
    assert_eq!(status(&late).await.held_tombstones, 0);
    assert_eq!(read(&late, ticket).await, Some(expected));
    assert_eq!(history(&late, ticket).await, lines);
}

/// More tombstones than one round deletes, with a restart in the middle.
#[tokio::test]
async fn restart_mid_backlog_keeps_progress() {
    let names: Vec<String> = (0..300).map(|n| format!("Backlog task {n:03}")).collect();
    let (mut deleting, tickets, person) = shared_tickets(&names).await;
    let peer = BoardBackend::start(1_000).await;
    join(&deleting, &peer, &person).await;
    rounds(&deleting, &peer, 2).await;
    for ticket in &tickets {
        delete(&deleting, ticket).await;
    }
    set_prompt(&deleting, "Written after the deletes").await;
    // Restart as soon as the first released tombstones are gone.
    let mut partway = 300;
    for _ in 0..6 {
        rounds(&deleting, &peer, 1).await;
        partway = status(&deleting).await.held_tombstones;
        if partway < 300 {
            break;
        }
    }
    assert!(partway < 300, "reclamation started before the restart");
    deleting.restart().await;
    rounds(&deleting, &peer, 6).await;
    assert_eq!(status(&deleting).await.held_tombstones, 0);
    assert_eq!(status(&peer).await.held_tombstones, 0);
    for ticket in &tickets {
        assert!(read(&deleting, ticket).await.is_none());
        assert!(read(&peer, ticket).await.is_none());
    }
}

#[tokio::test]
async fn a_reader_of_a_reclaimed_tail_still_drains_its_peer() {
    let (board, _, _) = baseline().await;
    activate_board_sharing(
        board.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let peer_id = uuid::Uuid::new_v4().to_string();
    let (mut receiver, mut peer) = tokio::io::duplex(4096);
    let events = board.events();
    let serve = async {
        let hello = receive(&mut peer).await;
        send(
            &mut peer,
            json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
        )
        .await;
        let ack = receive(&mut peer).await;
        assert_eq!(ack["received_through"], 0);
        // Model the wire of a peer whose whole remaining tail was reclaimed.
        // Phase 1's successor-based compactor still needs a later witness.
        send(
            &mut peer,
            json!({"received_through":ack["drain_through"],
                              "settled_through":ack["drain_through"],"drain_through":20}),
        )
        .await;
        assert_eq!(receive(&mut peer).await, json!([]));
        send(&mut peer, json!([])).await;

        let hello = receive(&mut peer).await;
        send(
            &mut peer,
            json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
        )
        .await;
        let ack = receive(&mut peer).await;
        assert_eq!(ack["received_through"], 20);
        send(
            &mut peer,
            json!({"received_through":ack["drain_through"],
                              "settled_through":ack["drain_through"],"drain_through":20}),
        )
        .await;
        assert_eq!(receive(&mut peer).await, json!([]));
        send(&mut peer, json!([])).await;
    };
    let client = async {
        for _ in 0..2 {
            ticketry_board_sync::synchronize(board.database(), &events, &peer_id, &mut receiver)
                .await
                .unwrap();
            assert!(!status(&board).await.waiting_on.iter().any(|wait| {
                wait.mac_id == peer_id && wait.reason == JournalWaitReason::Draining
            }));
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(client, serve);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn an_idle_pair_writes_nothing_to_the_journal() {
    let (source, _, _) = baseline().await;
    let person = activate_board_sharing(
        source.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let other = BoardBackend::start(1_000).await;
    join(&source, &other, &person).await;
    rounds(&source, &other, 4).await;
    let before = (
        status(&source).await.held_changes,
        status(&other).await.held_changes,
    );
    rounds(&source, &other, 20).await;
    assert_eq!(
        (
            status(&source).await.held_changes,
            status(&other).await.held_changes
        ),
        before
    );
}
