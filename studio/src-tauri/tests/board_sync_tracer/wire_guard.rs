use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::{baseline, whole_board::field};

#[tokio::test]
async fn incoming_changes_cannot_write_a_local_visibility_column() {
    let (board, module, _) = baseline().await;
    field(
        &board,
        "mutation($id:String!){update_module_presentation(module_id:$id,tab_hidden:false){moduleId}}",
        json!({"id":module}),
        "update_module_presentation",
    ).await;
    board.install_sync(&[]).await;

    let (mut receiver, mut peer) = tokio::io::duplex(4096);
    let peer_id = uuid::Uuid::new_v4().to_string();
    let row_id = uuid::Uuid::parse_str(&module).unwrap().simple().to_string();
    let events = board.events();
    let serve = async {
        let hello = receive(&mut peer).await;
        send(
            &mut peer,
            json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
        )
        .await;
        let empty_ack = json!({"received_through":0,"drain_through":0,"settled_through":0});
        assert_eq!(receive(&mut peer).await, empty_ack);
        send(&mut peer, empty_ack).await;
        assert_eq!(receive(&mut peer).await, json!([]));
        send(&mut peer, json!([{
            "sequence":1, "change_id":uuid::Uuid::new_v4().simple().to_string(), "mac_id":peer_id,
            "author":null, "physical_ms":2000, "logical":1, "table_name":"worktracker_modulepresentation",
            "row_id":row_id, "present":true, "seen":{}, "fields":["rank","tab_hidden"],
            "row":{"module_id":row_id,"rank":"V","tab_hidden":1}
        }])).await;
    };
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(
            ticketry_board_sync::synchronize(board.database(), &events, &peer_id, &mut receiver),
            serve
        )
    })
    .await
    .unwrap();
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("invalid board change"));

    let presentation = field(
        &board,
        "{worktrackerModulepresentation{nodes{moduleId rank tabHidden}}}",
        json!({}),
        "worktrackerModulepresentation",
    )
    .await;
    assert_eq!(presentation["nodes"][0]["tabHidden"], false);
    assert_ne!(presentation["nodes"][0]["rank"], "V");
}

/// The settled value must lie in `0..=received_through`; the other cursor
/// fields here are valid, so only that rule can refuse the round.
#[tokio::test]
async fn a_settled_cursor_outside_the_received_cursor_is_refused() {
    let (board, _, _) = baseline().await;
    board.install_sync(&[]).await;
    for settled_through in [-1, 1] {
        let (mut receiver, mut peer) = tokio::io::duplex(4096);
        let peer_id = uuid::Uuid::new_v4().to_string();
        let events = board.events();
        let serve = async {
            let hello = receive(&mut peer).await;
            send(
                &mut peer,
                json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
            )
            .await;
            assert_eq!(
                receive(&mut peer).await,
                json!({"received_through":0,"drain_through":0,"settled_through":0})
            );
            send(
                &mut peer,
                json!({"received_through":0,"drain_through":0,"settled_through":settled_through}),
            )
            .await;
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(
                ticketry_board_sync::synchronize(
                    board.database(),
                    &events,
                    &peer_id,
                    &mut receiver
                ),
                serve
            )
        })
        .await
        .unwrap();
        let error = result.unwrap_err().to_string();
        assert!(error.contains("invalid sync cursor"), "{error}");
    }
}

pub(super) async fn send(stream: &mut DuplexStream, value: Value) {
    let bytes = serde_json::to_vec(&value).unwrap();
    stream.write_u32(bytes.len() as u32).await.unwrap();
    stream.write_all(&bytes).await.unwrap();
}

pub(super) async fn receive(stream: &mut DuplexStream) -> Value {
    let mut bytes = vec![0; stream.read_u32().await.unwrap() as usize];
    stream.read_exact(&mut bytes).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn a_version_or_migration_pause_does_not_spend_pending_edits() {
    let (left, id, _) = baseline().await;
    let right = super::BoardBackend::start(1_000).await;
    let actor = ticketry_work_management::activate_board_sharing(
        left.database(),
        "Source Mac",
        ticketry_settings::BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    let joined = super::join::join(&left, &right, &actor.person_id).await;
    let mut link = super::BoardLink::new();
    super::sync(&left, &right, &mut link).await;
    super::edit(&left, &id, Some("Edited while waiting"), None).await;

    for older_format in [true, false] {
        let (mut receiver, mut peer) = tokio::io::duplex(8192);
        let events = left.events();
        let serve = async {
            let mut hello = receive(&mut peer).await;
            hello["mac_id"] = json!(right.mac_id());
            if older_format {
                // Protocol 14 lacks portable workspace tabs and workflow removals.
                hello["protocol"] = json!(14);
            } else {
                let migrations = hello["migrations"].as_array_mut().unwrap();
                assert!(migrations.pop().is_some());
            }
            send(&mut peer, hello).await;
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(
                ticketry_board_sync::synchronize(
                    left.database(),
                    &events,
                    right.mac_id(),
                    &mut receiver,
                ),
                serve
            )
        })
        .await
        .unwrap();
        assert!(result.unwrap_err().to_string().contains(&format!(
            "sync paused: update Ticketry on {}",
            joined.local_mac.mac_name
        )));
        assert_eq!(super::read(&right, &id).await["name"], "Original");
    }

    super::sync(&left, &right, &mut link).await;
    assert_eq!(
        super::read(&right, &id).await["name"],
        "Edited while waiting"
    );
}

// A compacted Studio status feed must not truncate the durable board log.
#[tokio::test]
async fn a_board_catches_up_across_batches_after_the_status_feed_is_compacted() {
    use ticketry_runs::{CompactionPolicy, RunsServices};

    let (left, right, id, project) = super::pair().await;
    let mut link = super::BoardLink::new();
    for i in 0..130 {
        super::edit(&left, &id, Some(&format!("Offline edit {i}")), None).await;
    }
    let compacted = RunsServices::new(left.database().clone())
        .compaction()
        .clone()
        .with_policy(CompactionPolicy {
            retention_days: -1,
            retained_events: 1,
            batch: 32,
        })
        .compact_project(&project.replace('-', ""))
        .await
        .unwrap();
    assert!(compacted.deleted >= 129, "{compacted:?}");
    assert_eq!(super::read(&right, &id).await["name"], "Original");

    for _ in 0..3 {
        super::sync(&left, &right, &mut link).await;
    }
    assert_eq!(super::read(&right, &id).await["name"], "Offline edit 129");
}

#[tokio::test]
async fn an_oversized_existing_row_does_not_block_delivery_of_subsequent_edits() {
    let (left, id, _) = super::baseline().await;
    let description = "x".repeat(4 * 1024 * 1024) + "Last line";
    left.seed_legacy_description(&id, &description).await;
    let right = super::BoardBackend::joined_from(&left, 1000).await;
    left.install_sync(&[&right]).await;
    let mut link = super::BoardLink::new();
    // The change captures a full row with the imported value. The public
    // request is small and remains within the GraphQL transport limit.
    super::edit(&left, &id, Some("First small edit"), None).await;
    super::edit(&left, &id, Some("Edit after the oversized frame"), None).await;
    let expected = "Edit after the oversized frame";
    assert_eq!(super::read(&left, &id).await["name"], expected);
    let mut row = super::read(&right, &id).await;
    for _ in 0..8 {
        super::sync(&left, &right, &mut link).await;
        row = super::read(&right, &id).await;
        if row["name"] == expected {
            break;
        }
    }
    let received = row["description"].as_str().unwrap();
    assert_eq!(received.len(), description.len());
    assert!(received.ends_with("Last line"));
    assert_eq!(row["name"], expected);
}

#[tokio::test]
async fn the_sender_pages_a_batch_by_encoded_size() {
    let (left, right, id, _) = super::pair().await;
    let mut link = super::BoardLink::new();
    let body = "x".repeat(900_000);
    for index in 0..6 {
        let description = format!("{body} edit {index}");
        super::edit(&left, &id, None, Some(&description)).await;
    }
    super::sync(&left, &right, &mut link).await;
    let first = super::read(&right, &id).await;
    assert!(first["description"].as_str().unwrap().ends_with("edit 3"));
    super::sync(&left, &right, &mut link).await;
    let last = super::read(&right, &id).await;
    assert!(last["description"].as_str().unwrap().ends_with("edit 5"));
}
