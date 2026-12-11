use std::time::Duration;

use serde_json::{json, Value};
use ticketry_board_sync::{synchronize_with_files, BoardBlobStore, MAX_BOARD_FILE_BYTES};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, create_attachment, prepare_existing_attachments,
    read_attachment_content, AttachmentStorage, CreateAttachment,
};

use super::{baseline, edit, ticket_history::history, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn an_offline_attachment_reaches_a_peer_and_a_later_joiner_by_digest() {
    let (source, ticket, project) = baseline().await;
    let peer = BoardBackend::start(1_000).await;
    let actor = activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    super::join::join(&source, &peer, &actor.person_id).await;
    let mut feed = peer.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");

    let bytes = vec![b'A'; 256 * 1024];
    let first = attach(&source, &ticket, "one.png", &bytes).await;
    let second = attach(&source, &ticket, "two.png", &bytes).await;
    assert!(list(&peer, &ticket).await.as_array().unwrap().is_empty());
    exchange(&source, &peer).await;

    let received = list(&peer, &ticket).await;
    let received = received.as_array().unwrap();
    assert_eq!(received.len(), 2);
    assert!(received.iter().all(
        |row| row["file"] == format!("board-blobs/{}", row["contentDigest"].as_str().unwrap())
    ));
    assert_eq!(received[0]["contentDigest"], received[1]["contentDigest"]);
    assert_eq!(read(&peer, &first).await, bytes);
    assert_eq!(read(&peer, &second).await, bytes);
    let change = feed.next().await;
    assert_eq!(change["event_kind"], "attachments.changed", "{change}");
    let peer_file = peer
        .data_directory()
        .join("media")
        .join(received[0]["file"].as_str().unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let inode = peer_file.metadata().unwrap().ino();
        exchange(&source, &peer).await;
        assert_eq!(
            peer_file.metadata().unwrap().ino(),
            inode,
            "a held blob was not sent again"
        );
    }
    std::fs::write(&peer_file, b"corrupt local blob").unwrap();
    exchange(&source, &peer).await;
    assert_eq!(read(&peer, &first).await, bytes);
    assert_eq!(
        std::fs::read_dir(peer.data_directory().join("media/board-blobs"))
            .unwrap()
            .count(),
        1
    );

    let late = BoardBackend::start(3_000).await;
    super::join::join(&source, &late, &actor.person_id).await;
    exchange(&source, &late).await;
    assert_eq!(read(&late, &first).await, bytes);

    assert_eq!(
        field(
            &source,
            "mutation($id:String!){delete_attachment(id:$id)}",
            json!({"id":first}),
            "delete_attachment"
        )
        .await,
        true
    );
    exchange(&source, &peer).await;
    assert_eq!(list(&peer, &ticket).await.as_array().unwrap().len(), 1);
    assert_eq!(read(&peer, &second).await, bytes);
}

#[tokio::test]
async fn an_unseen_attachment_keeps_its_ticket_and_travels_by_digest() {
    let (left, ticket, _) = baseline().await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let existing_bytes = b"attachment already present on both Macs";
    let existing_id = attach(&left, &ticket, "existing.txt", existing_bytes).await;
    edit(&left, &ticket, Some("First name"), None).await;
    edit(&right, &ticket, Some("Second name"), None).await;
    exchange(&left, &right).await;
    assert_eq!(read(&right, &existing_id).await, existing_bytes);
    let existing_history = history(&left, &ticket).await;
    assert_eq!(existing_history.len(), 1);
    assert_eq!(existing_history[0]["field"], "name");
    assert_eq!(history(&right, &ticket).await, existing_history);

    let bytes = b"attachment created while offline";
    let id = attach(&right, &ticket, "offline.txt", bytes).await;
    let deleted = field(
        &left,
        "mutation($id:String!){delete_work_item(id:$id)}",
        json!({"id":ticket}),
        "delete_work_item",
    )
    .await;
    assert_eq!(deleted, true);
    assert_eq!(list(&left, &ticket).await, json!([]));
    assert!(history(&left, &ticket).await.is_empty());

    exchange(&left, &right).await;
    for board in [&left, &right] {
        assert_eq!(
            list(board, &ticket).await.as_array().unwrap().len(),
            2,
            "both attachment rows should exist on {}",
            board.mac_id()
        );
        assert_eq!(read(board, &id).await, bytes);
        assert_eq!(read(board, &existing_id).await, existing_bytes);
        let entries = history(board, &ticket).await;
        assert!(entries.contains(&existing_history[0]));
        assert!(entries.iter().any(|entry| entry["field"] == "delete"));
    }
}

#[tokio::test]
async fn an_attachment_over_the_limit_stays_here_and_says_so_in_history() {
    let (source, ticket, _) = baseline().await;
    let peer = BoardBackend::start(1_000).await;
    let actor = activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    super::join::join(&source, &peer, &actor.person_id).await;

    let too_large = vec![b'A'; MAX_BOARD_FILE_BYTES as usize + 1];
    attach(&source, &ticket, "screen-recording.mov", &too_large).await;
    let lines = oversized_lines(&source, &ticket).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["field"], "attachment:screen-recording.mov");
    assert_eq!(lines[0]["winningValue"], json!(MAX_BOARD_FILE_BYTES + 1));
    assert_eq!(lines[0]["winningMacId"], source.mac_id());
    assert_eq!(lines[0]["winningPersonLabel"], "Casey");

    prepare_existing_attachments(source.database(), &storage(&source))
        .await
        .unwrap();
    assert_eq!(oversized_lines(&source, &ticket).await, lines);

    exchange(&source, &peer).await;
    assert!(list(&peer, &ticket).await.as_array().unwrap().is_empty());
    assert_eq!(oversized_lines(&peer, &ticket).await, lines);
}

#[tokio::test]
async fn an_oversized_attachment_from_before_sharing_gets_its_line_once_shared() {
    let (source, ticket, _) = baseline().await;
    let too_large = vec![b'A'; MAX_BOARD_FILE_BYTES as usize + 1];
    attach(&source, &ticket, "archive.zip", &too_large).await;
    prepare_existing_attachments(source.database(), &storage(&source))
        .await
        .unwrap();
    assert!(oversized_lines(&source, &ticket).await.is_empty());

    activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    for _ in 0..2 {
        prepare_existing_attachments(source.database(), &storage(&source))
            .await
            .unwrap();
    }
    let lines = oversized_lines(&source, &ticket).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["field"], "attachment:archive.zip");
}

async fn oversized_lines(board: &BoardBackend, ticket: &str) -> Vec<Value> {
    history(board, ticket)
        .await
        .into_iter()
        .filter(|entry| entry["kind"] == "file_too_large")
        .collect()
}

async fn attach(board: &BoardBackend, ticket: &str, filename: &str, bytes: &[u8]) -> String {
    create_attachment(
        board.database(),
        &storage(board),
        CreateAttachment {
            issue_id: ticket.to_owned(),
            filename: filename.to_owned(),
            mime_type: Some("image/png".into()),
            content: bytes.to_vec(),
        },
    )
    .await
    .unwrap()
    .id
}

async fn read(board: &BoardBackend, id: &str) -> Vec<u8> {
    read_attachment_content(board.database(), &storage(board), id)
        .await
        .unwrap()
        .unwrap()
        .bytes
}

fn storage(board: &BoardBackend) -> AttachmentStorage {
    AttachmentStorage::new(board.data_directory().join("media"))
}

async fn list(board: &BoardBackend, ticket: &str) -> Value {
    field(board,
        "query($id:String!){worktrackerAttachment(filters:{issueId:{eq:$id}}){nodes{id file contentDigest}}}",
        json!({"id":ticket.replace('-', "")}),
        "worktrackerAttachment",
    ).await["nodes"].clone()
}

pub(super) async fn exchange(source: &BoardBackend, peer: &BoardBackend) {
    let mut link = BoardLink::new();
    let mut opened = super::link_choice::open(source, peer, &mut link).await;
    let a_files = BoardBlobStore::new(source.data_directory());
    let b_files = BoardBlobStore::new(peer.data_directory());
    let a_events = source.events();
    let b_events = peer.events();
    tokio::time::timeout(Duration::from_secs(15), async {
        tokio::try_join!(
            synchronize_with_files(
                source.database(),
                &a_events,
                peer.mac_id(),
                &mut opened.left,
                &a_files
            ),
            synchronize_with_files(
                peer.database(),
                &b_events,
                source.mac_id(),
                &mut opened.right,
                &b_files
            ),
        )
        .unwrap();
    })
    .await
    .unwrap();
    opened.close().await;
}
