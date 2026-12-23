use ticketry_chat_host::ChatHostStatus;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, leave_board, prepare_board_join_identity,
    prepare_board_join_offer, JoinBoardRequest,
};
use tokio::time;

use super::{
    peer_health,
    sharing_mac_fixture::{open_board, port_available, SharingMac},
    CHECK_INTERVAL,
};
use crate::desktop::board_join_quiescence::DesktopJoinQuiescence;

#[tokio::test]
async fn leaving_closes_the_board_listener_and_rejoining_rebinds_it() {
    let local = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let (_local_guard, local_runtime) = open_board(local.path()).await;
    let (_source_guard, source_runtime) = open_board(source.path()).await;
    let database = local_runtime.commands();
    let old = activate_board_sharing(database, "Local Mac", BoardPersonChoice::new_person("Alex"))
        .await
        .unwrap();
    let owner = activate_board_sharing(
        source_runtime.commands(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();

    let mut mac = SharingMac::start(local.path(), &local_runtime, "listener-lifecycle").await;
    let first = mac.bound_port("activation").await;

    assert!(leave_board(database).await.unwrap());
    wait_for("the listening port to close after leave", || {
        port_available(first).then_some(())
    })
    .await;
    wait_for("the runtime to observe sharing off", || {
        peer_health(&mac.state()).local_mac.is_none().then_some(())
    })
    .await;
    assert!(
        mac.binds.try_recv().is_err(),
        "sharing off must leave the listener closed"
    );
    assert_eq!(mac.host.status(), ChatHostStatus::Ready);

    let joining_mac_id = prepare_board_join_identity(database, &owner.mac_id)
        .await
        .unwrap();
    assert_ne!(joining_mac_id, old.mac_id);
    let offer =
        prepare_board_join_offer(source_runtime.commands(), &joining_mac_id, &joining_mac_id)
            .await
            .unwrap();
    let joined = join_shared_board(
        database,
        JoinBoardRequest {
            data_directory: local.path(),
            joining_mac_id: &joining_mac_id,
            authenticated_peer: &owner.mac_id,
            snapshot: &offer.snapshot,
            numbers: &offer.numbers,
            mac_name: "Local Mac",
            person: BoardPersonChoice::Existing(owner.person_id),
            accepts_remote_launches: None,
            pending_work: &DesktopJoinQuiescence,
        },
    )
    .await
    .unwrap();
    assert_eq!(joined.local_mac.mac_id, joining_mac_id);
    let rebound = mac.bound_port("rejoin").await;

    mac.stop().await;
    assert!(port_available(rebound));
}

async fn wait_for<T>(what: &str, mut observe: impl FnMut() -> Option<T>) -> T {
    time::timeout(CHECK_INTERVAL * 3, async {
        loop {
            if let Some(value) = observe() {
                return value;
            }
            time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}
