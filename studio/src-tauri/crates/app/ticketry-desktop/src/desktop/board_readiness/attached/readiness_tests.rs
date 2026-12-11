//! Readiness projection: local facts, each Mac's own report, and unasked Macs.

use super::*;

#[test]
fn reports_local_facts_without_claiming_remote_board_reachability() {
    let state = from_linked_peers(
        Some(LinkedPeerReadiness {
            linked_environments_enabled: Some(false),
            session_has_access_write: None,
            session_has_terminal_operate: None,
            preview_tunnel_enabled: None,
        }),
        vec![LinkedPeer {
            environment_id: "office".into(),
            label: "Office Mac".into(),
            access: "read-only".into(),
            status: "reachable".into(),
        }],
        &BoardPeerHealth::default(),
        &HashMap::new(),
    );
    let encoded = serde_json::to_value(state).unwrap();
    assert_eq!(
        encoded,
        serde_json::json!({
            "kind": "available", "activationReady": false, "localMissing": ["linked-environments"],
            "macs": [{
                "linkId": "office", "name": "Office Mac",
                "missing": ["outbound-full-access"], "board": "unchecked",
                "checkedOnMac": false
            }]
        })
    );
}

fn linked(environment_id: &str, label: &str) -> LinkedPeer {
    LinkedPeer {
        environment_id: environment_id.into(),
        label: label.into(),
        access: "full-access".into(),
        status: "reachable".into(),
    }
}

#[test]
fn lists_each_macs_own_report_and_marks_unasked_macs_not_checked() {
    let mut health = BoardPeerHealth::default();
    for (mac, environment) in [("office", "office-link"), ("studio", "studio-link")] {
        health.environments.insert(mac.into(), environment.into());
        health.statuses.insert(
            mac.into(),
            BoardPeerStatus::InStep {
                accepts_remote_launches: None,
            },
        );
    }
    let reports = HashMap::from([
        (
            "office-link".to_owned(),
            PeerReport::Answered(crate::desktop::board_peer_link_view::PeerLinkView {
                link_back: Some("auto".into()),
                preview_tunnel_enabled: Some(false),
            }),
        ),
        ("studio-link".to_owned(), PeerReport::NotChecked),
    ]);
    let state = from_linked_peers(
        Some(LinkedPeerReadiness {
            linked_environments_enabled: Some(true),
            session_has_access_write: Some(true),
            session_has_terminal_operate: Some(true),
            preview_tunnel_enabled: Some(false),
        }),
        vec![
            linked("office-link", "Office Mac"),
            linked("studio-link", "Studio Mac"),
            linked("laptop-link", "Laptop"),
        ],
        &health,
        &reports,
    );
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        serde_json::json!({
            "kind": "available", "activationReady": true, "localMissing": ["preview-tunnel"],
            "macs": [{
                "linkId": "office-link", "boardMacId": "office", "name": "Office Mac",
                "missing": ["inbound-full-access", "preview-tunnel"],
                "board": "reachable", "checkedOnMac": true
            }, {
                "linkId": "studio-link", "boardMacId": "studio", "name": "Studio Mac",
                "missing": [], "board": "reachable", "checkedOnMac": false
            }, {
                "linkId": "laptop-link", "name": "Laptop",
                "missing": [], "board": "unchecked", "checkedOnMac": false
            }]
        })
    );
}

#[test]
fn activation_requires_every_fact_to_be_verified() {
    let ready = LinkedPeerReadiness {
        linked_environments_enabled: Some(true),
        session_has_access_write: Some(true),
        session_has_terminal_operate: Some(true),
        preview_tunnel_enabled: Some(false),
    };
    assert!(local_facts_support_activation(ready));
    assert!(!local_facts_support_activation(LinkedPeerReadiness {
        session_has_terminal_operate: None,
        ..ready
    }));
    assert!(!local_facts_support_activation(LinkedPeerReadiness {
        session_has_access_write: Some(false),
        ..ready
    }));
}
