use sea_orm::ConnectionTrait;
use serde_json::json;
use ticketry_settings::{
    accepts_remote_launches, has_departed, local_board_mac_id, BoardPersonChoice,
};
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, prepare_board_join_identity,
    prepare_board_join_offer, remove_board_mac, BoardJoinOffer, JoinBoardRequest, JoinedBoard,
};

use super::{
    baseline, edit, join::backup_count, read, sync, whole_board::field, BoardBackend, BoardLink,
};

#[tokio::test]
async fn first_join_prepares_a_stable_identity_without_activating_or_replacing_the_board() {
    let (source, ticket, _) = baseline().await;
    let (receiver, old_ticket, _) = baseline().await;
    receiver
        .database()
        .execute_unprepared("DELETE FROM board_sync_clock")
        .await
        .unwrap();
    let actor = activate_board_sharing(
        source.database(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();

    let candidate = prepare_board_join_identity(receiver.database(), source.mac_id())
        .await
        .unwrap();
    assert_eq!(
        prepare_board_join_identity(receiver.database(), source.mac_id())
            .await
            .unwrap(),
        candidate
    );
    assert_eq!(local_board_mac_id(receiver.database()).await.unwrap(), None);
    assert_eq!(read(&receiver, &old_ticket).await["name"], "Original");
    assert_eq!(backup_count(&receiver), 0);

    let offer = prepare_board_join_offer(source.database(), &candidate, &candidate)
        .await
        .unwrap();
    let joined = adopt(
        &receiver,
        source.mac_id(),
        &candidate,
        &offer,
        &actor.person_id,
        Some(true),
    )
    .await
    .unwrap();

    assert_eq!(joined.local_mac.mac_id, candidate);
    assert_eq!(read(&receiver, &ticket).await["name"], "Original");
    assert!(accepts_remote_launches(receiver.database()).await.unwrap());
    let original = ticketry_work_management::open(&joined.backup)
        .await
        .unwrap();
    assert_eq!(local_board_mac_id(&original).await.unwrap(), None);
    assert_eq!(
        prepare_board_join_identity(receiver.database(), source.mac_id())
            .await
            .unwrap(),
        candidate
    );
}

#[tokio::test]
async fn rejoin_preserves_departed_membership_until_backup_and_adoption_commit() {
    let (source, ticket, _) = baseline().await;
    let (receiver, _, _) = baseline().await;
    let actor = activate_board_sharing(
        source.database(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let departed = receiver.mac_id();
    let initial = prepare_board_join_offer(source.database(), departed, departed)
        .await
        .unwrap();
    let first = adopt(
        &receiver,
        source.mac_id(),
        departed,
        &initial,
        &actor.person_id,
        Some(true),
    )
    .await
    .unwrap();
    sync(&source, &receiver, &mut BoardLink::new()).await;
    field(
        &receiver,
        "mutation { leave_shared_board }",
        json!({}),
        "leave_shared_board",
    )
    .await;
    remove_board_mac(source.database(), departed).await.unwrap();
    edit(
        &source,
        &ticket,
        Some("Changed while receiver was away"),
        None,
    )
    .await;

    let candidate = prepare_board_join_identity(receiver.database(), source.mac_id())
        .await
        .unwrap();
    assert_ne!(candidate, departed);
    assert_eq!(
        prepare_board_join_identity(receiver.database(), source.mac_id())
            .await
            .unwrap(),
        candidate
    );
    assert_eq!(
        local_board_mac_id(receiver.database())
            .await
            .unwrap()
            .as_deref(),
        Some(departed)
    );
    assert!(has_departed(receiver.database(), departed).await.unwrap());
    assert_eq!(read(&receiver, &ticket).await["name"], "Original");
    assert_eq!(backup_count(&receiver), 1);
    assert!(adopt(
        &receiver,
        source.mac_id(),
        departed,
        &initial,
        &actor.person_id,
        None
    )
    .await
    .is_err());

    let offer = prepare_board_join_offer(source.database(), &candidate, &candidate)
        .await
        .unwrap();
    assert!(adopt(
        &receiver,
        source.mac_id(),
        &candidate,
        &offer,
        &uuid::Uuid::new_v4().to_string(),
        Some(false),
    )
    .await
    .is_err());
    assert_eq!(
        local_board_mac_id(receiver.database())
            .await
            .unwrap()
            .as_deref(),
        Some(departed)
    );
    assert!(accepts_remote_launches(receiver.database()).await.unwrap());
    assert_eq!(read(&receiver, &ticket).await["name"], "Original");
    assert_eq!(backup_count(&receiver), 1);

    let renewed = adopt(
        &receiver,
        source.mac_id(),
        &candidate,
        &offer,
        &actor.person_id,
        None,
    )
    .await
    .unwrap();
    assert_eq!(renewed.local_mac.mac_id, candidate);
    assert_ne!(renewed.backup, first.backup);
    assert_eq!(
        read(&receiver, &ticket).await["name"],
        "Changed while receiver was away"
    );
    assert!(has_departed(receiver.database(), departed).await.unwrap());
    assert!(!has_departed(receiver.database(), &candidate).await.unwrap());
    assert!(accepts_remote_launches(receiver.database()).await.unwrap());
    let backup = ticketry_work_management::open(&renewed.backup)
        .await
        .unwrap();
    assert_eq!(
        local_board_mac_id(&backup).await.unwrap().as_deref(),
        Some(departed)
    );
    assert!(has_departed(&backup, departed).await.unwrap());

    let replay = adopt(
        &receiver,
        source.mac_id(),
        &candidate,
        &offer,
        &actor.person_id,
        None,
    )
    .await
    .unwrap();
    assert_eq!(replay.backup, renewed.backup);
    assert_eq!(backup_count(&receiver), 2);
}

async fn adopt(
    receiver: &BoardBackend,
    source: &str,
    joining_mac_id: &str,
    offer: &BoardJoinOffer,
    person_id: &str,
    accepts_remote_launches: Option<bool>,
) -> Result<JoinedBoard, ticketry_work_management::BoardJoinError> {
    join_shared_board(
        receiver.database(),
        JoinBoardRequest {
            data_directory: receiver.data_directory(),
            joining_mac_id,
            authenticated_peer: source,
            snapshot: &offer.snapshot,
            numbers: &offer.numbers,
            mac_name: "Receiver Mac",
            person: BoardPersonChoice::Existing(person_id.to_owned()),
            accepts_remote_launches,
            pending_work: &crate::board_backend::AppJoinQuiescence,
        },
    )
    .await
}
