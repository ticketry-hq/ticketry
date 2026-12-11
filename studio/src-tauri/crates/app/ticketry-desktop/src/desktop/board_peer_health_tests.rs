use std::{collections::HashMap, io};

use sea_orm::DbErr;
use ticketry_chat_host::{LinkedPeer, LinkedPeerError};
use ticketry_runs::BoardPeerLaunchStatus;

use super::{PeerFailure, RosterPeer, project};
use crate::desktop::board_readiness::BoardPeerStatus;

fn peer() -> RosterPeer {
    RosterPeer {
        id: "office".into(),
        environment: Some("office-t3".into()),
        launch: Some(BoardPeerLaunchStatus {
            reachable: true,
            accepts_remote_launches: Some(true),
        }),
    }
}

fn linked(access: &str) -> LinkedPeer {
    LinkedPeer {
        environment_id: "office-t3".into(),
        label: "Office Mac".into(),
        access: access.into(),
        status: "reachable".into(),
    }
}

#[test]
fn restart_needs_a_live_link_but_retains_the_last_launch_preference() {
    let peers = [peer()];
    let failures = HashMap::new();
    let stale = project("home", &peers, None, |_| false, &failures);
    assert_eq!(
        stale.statuses["office"],
        BoardPeerStatus::Unreachable {
            accepts_remote_launches: Some(true),
        }
    );
    let active = project(
        "home",
        &peers,
        Some(vec![linked("full-access")]),
        |_| true,
        &failures,
    );
    assert_eq!(
        active.statuses["office"],
        BoardPeerStatus::InStep {
            accepts_remote_launches: Some(true),
        }
    );
    assert_eq!(active.environments["office"], "office-t3");
}

#[test]
fn version_and_link_refusals_clear_after_a_successful_compatible_round() {
    let mut peers = [peer()];
    peers[0].launch.as_mut().unwrap().reachable = false;
    let failures = HashMap::from([(
        "office".into(),
        PeerFailure::from_sync(DbErr::Custom(
            "sync paused: update Ticketry on Home Mac".into(),
        )),
    )]);
    let waiting = project("home", &peers, None, |_| true, &failures);
    assert_eq!(
        waiting.statuses["office"],
        BoardPeerStatus::Version {
            update_mac_name: "Home Mac".into(),
        }
    );
    for facts in [Some(vec![]), Some(vec![linked("read-only")])] {
        let refused = project("home", &peers, facts, |_| true, &failures);
        assert_eq!(refused.statuses["office"], BoardPeerStatus::Unqualified);
    }
    peers[0].launch.as_mut().unwrap().reachable = true;
    let recovered = project(
        "home",
        &peers,
        Some(vec![linked("full-access")]),
        |_| true,
        &failures,
    );
    assert!(matches!(
        recovered.statuses["office"],
        BoardPeerStatus::InStep { .. }
    ));

    let departed = project(
        "home",
        &[],
        Some(vec![linked("full-access")]),
        |_| true,
        &failures,
    );
    assert!(departed.statuses.is_empty());
    assert!(departed.environments.is_empty());
}

#[test]
fn transport_and_compatibility_failures_have_distinct_recovery_facts() {
    assert_eq!(
        PeerFailure::from_dial(&io::Error::other(LinkedPeerError::FullAccessRequired)),
        PeerFailure::Unqualified,
    );
    assert_eq!(
        PeerFailure::from_dial(&io::Error::other(LinkedPeerError::TunnelTimedOut)),
        PeerFailure::Unreachable,
    );
    assert_eq!(
        PeerFailure::from_sync(DbErr::Custom(
            "sync paused: Ticketry migrations differ on Home Mac and Office Mac".into()
        )),
        PeerFailure::Version("Home Mac and Office Mac".into()),
    );
    assert_eq!(
        PeerFailure::from_sync(DbErr::Custom("board link stopped".into())),
        PeerFailure::Unreachable,
    );
}

#[test]
fn a_refusal_that_protects_deleted_work_stays_until_the_mac_is_removed() {
    let failure = PeerFailure::from_sync(DbErr::Custom(
        "Sync stopped to protect deleted work: a change from Office Mac contradicts work this Mac already released.".into(),
    ));
    assert_eq!(failure, PeerFailure::Protected);
    let mut peers = [peer()];
    peers[0].launch.as_mut().unwrap().reachable = false;
    let failures = HashMap::from([("office".into(), failure)]);
    let stopped = project("home", &peers, None, |_| true, &failures);
    assert_eq!(stopped.statuses["office"], BoardPeerStatus::Protected);
    // A retry reconnects before apply refuses again: the notice must not flicker.
    peers[0].launch.as_mut().unwrap().reachable = true;
    let retrying = project("home", &peers, None, |_| true, &failures);
    assert_eq!(retrying.statuses["office"], BoardPeerStatus::Protected);
    let removed = project("home", &[], None, |_| true, &failures);
    assert!(removed.statuses.is_empty());
    assert_eq!(
        serde_json::to_value(&stopped.statuses["office"]).unwrap(),
        serde_json::json!({ "kind": "protected" })
    );
}
