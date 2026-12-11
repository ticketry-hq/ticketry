use super::{baseline, sync, BoardBackend, BoardLink};
use serde_json::json;
use ticketry_runs::board_peer_launch_status;
use ticketry_settings::{accepts_remote_launches, require_remote_launch_consent};

async fn update_setting(board: &BoardBackend, enabled: bool) {
    let response = board.graphql(
        "mutation($enabled:Boolean!){update_remote_launch_setting(enabled:$enabled){scope key value}}",
        json!({"enabled":enabled}),
    ).await;
    assert!(response["errors"].is_null(), "{response}");
    let setting = &response["data"]["update_remote_launch_setting"];
    assert_eq!(setting["scope"], "host");
    assert_eq!(setting["key"], "accepts_remote_launches");
    assert_eq!(setting["value"], enabled);
}

#[tokio::test]
async fn advertises_a_local_preference_only_while_the_peer_is_reachable() {
    let (left, _, _) = baseline().await;
    let right = BoardBackend::joined_from(&left, 2000).await;
    left.install_sync(&[&right]).await;
    let mut link = BoardLink::new();

    assert_eq!(
        require_remote_launch_consent(right.database())
            .await
            .unwrap_err()
            .code(),
        "remote_launch_not_accepted",
    );
    sync(&left, &right, &mut link).await;
    assert_eq!(
        board_peer_launch_status(left.database(), right.mac_id())
            .await
            .unwrap()
            .unwrap()
            .accepts_remote_launches,
        Some(false),
    );

    update_setting(&right, true).await;
    require_remote_launch_consent(right.database())
        .await
        .unwrap();
    sync(&left, &right, &mut link).await;
    let seen = board_peer_launch_status(left.database(), right.mac_id())
        .await
        .unwrap()
        .unwrap();
    assert!(seen.reachable);
    assert_eq!(seen.accepts_remote_launches, Some(true));
    assert!(!accepts_remote_launches(left.database()).await.unwrap());

    ticketry_board_sync::mark_peer_unreachable(left.database(), &left.events(), right.mac_id())
        .await
        .unwrap();
    let stale = board_peer_launch_status(left.database(), right.mac_id())
        .await
        .unwrap()
        .unwrap();
    assert!(!stale.reachable);
    assert_eq!(stale.accepts_remote_launches, Some(true));

    update_setting(&right, false).await;
    sync(&left, &right, &mut link).await;
    let seen = board_peer_launch_status(left.database(), right.mac_id())
        .await
        .unwrap()
        .unwrap();
    assert!(seen.reachable);
    assert_eq!(seen.accepts_remote_launches, Some(false));
}
