use super::*;
use sea_orm::{ConnectionTrait, Database, TransactionTrait};

const MODULE: &str = "6f1c0a52-3b6e-4d0f-9a43-1f8e2c7d5b90";

async fn board() -> DatabaseConnection {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    ticketry_settings::install_board_people_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(
            "INSERT INTO board_people VALUES ('person', 'Person');
             INSERT INTO board_macs VALUES ('here', 'here Mac', 'person');",
        )
        .await
        .unwrap();
    let transaction = database.begin().await.unwrap();
    ticketry_settings::initialize_board_mac_identity(&transaction, "here")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    ticketry_settings::install_board_membership_schema(&database)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_workspace_presence(&database)
        .await
        .unwrap();
    ticketry_runs::install_board_run_presence(&database)
        .await
        .unwrap();
    ticketry_runs::install_board_peer_launch_consent(&database)
        .await
        .unwrap();
    database
}

/// One Board Mac with its published folder presence and launch consent.
async fn mac(
    database: &DatabaseConnection,
    id: &str,
    folder: Option<bool>,
    consent: Option<Option<bool>>,
) {
    database
        .execute_unprepared(&format!(
            "INSERT OR IGNORE INTO board_macs VALUES ('{id}', '{id} Mac', 'person');"
        ))
        .await
        .unwrap();
    if let Some(available) = folder {
        let module = Uuid::parse_str(MODULE).unwrap().simple().to_string();
        database
            .execute_unprepared(&format!(
                "INSERT INTO board_module_folder_presence VALUES ('{id}', '{module}', {}, NULL);",
                u8::from(available)
            ))
            .await
            .unwrap();
    }
    if let Some(accepts) = consent {
        let accepts = accepts.map_or("NULL".to_owned(), |value| u8::from(value).to_string());
        database
            .execute_unprepared(&format!(
                "INSERT INTO board_run_reachability VALUES ('{id}', 1, {accepts});"
            ))
            .await
            .unwrap();
    }
}

async fn offered(database: &DatabaseConnection) -> Vec<String> {
    let mut ids: Vec<_> = send_to_candidates(database, "here", MODULE)
        .await
        .unwrap()
        .into_iter()
        .map(|candidate| candidate.mac_id)
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn send_to_offers_only_macs_with_the_module_folder_that_accept_launches() {
    let database = board().await;
    mac(&database, "ready", Some(true), Some(Some(true))).await;
    mac(&database, "no-folder-row", None, Some(Some(true))).await;
    mac(&database, "folder-gone", Some(false), Some(Some(true))).await;
    mac(&database, "refuses", Some(true), Some(Some(false))).await;
    mac(&database, "consent-unknown", Some(true), Some(None)).await;
    mac(&database, "never-reported", Some(true), None).await;

    assert_eq!(offered(&database).await, ["ready"]);
    let ready = send_to_candidates(&database, "here", MODULE).await.unwrap();
    assert_eq!(
        ready,
        [SendToCandidate {
            mac_id: "ready".into(),
            name: "ready Mac".into(),
        }]
    );
}

#[tokio::test]
async fn send_to_never_offers_this_mac_or_a_departed_mac() {
    let database = board().await;
    mac(&database, "here", Some(true), Some(Some(true))).await;
    mac(&database, "ready", Some(true), Some(Some(true))).await;
    mac(&database, "removed", Some(true), Some(Some(true))).await;
    mac(&database, "left", Some(true), Some(Some(true))).await;
    database
        .execute_unprepared(
            "INSERT INTO board_mac_departures VALUES
                ('d1', 'removed', 'here', 'remove'),
                ('d2', 'left', 'left', 'leave');",
        )
        .await
        .unwrap();

    assert_eq!(offered(&database).await, ["ready"]);
}

#[tokio::test]
async fn an_unreachable_mac_keeps_its_last_consent_but_is_never_ready() {
    let database = board().await;
    mac(&database, "away", Some(true), Some(Some(true))).await;
    // Going unreachable keeps the last reported consent (COALESCE in the upsert).
    database
        .execute_unprepared(
            "UPDATE board_run_reachability SET reachable = 0 WHERE board_mac_id = 'away';",
        )
        .await
        .unwrap();
    assert_eq!(offered(&database).await, ["away"]);

    let reason = |status: Option<&BoardPeerStatus>| match peer_unavailable(status) {
        Some(MoveAvailability::Unavailable { reason }) => reason,
        _ => panic!("an unhealthy Mac must be unavailable with a reason"),
    };
    assert_eq!(
        reason(Some(&BoardPeerStatus::Unreachable {
            accepts_remote_launches: Some(true),
        })),
        "This Mac is unreachable."
    );
    assert_eq!(reason(None), "This Mac is unreachable.");
    assert_eq!(
        reason(Some(&BoardPeerStatus::InStep {
            accepts_remote_launches: Some(false),
        })),
        "This Mac has not confirmed that it accepts launches."
    );
    assert_eq!(
        reason(Some(&BoardPeerStatus::InStep {
            accepts_remote_launches: None,
        })),
        "This Mac has not confirmed that it accepts launches."
    );
    assert_eq!(
        reason(Some(&BoardPeerStatus::Version {
            update_mac_name: "Office Mac".into(),
        })),
        "Update Ticketry on Office Mac to move this chat."
    );
    assert_eq!(
        reason(Some(&BoardPeerStatus::Unqualified)),
        "This Mac needs a Full access T3 Code link."
    );
    assert!(peer_unavailable(Some(&BoardPeerStatus::InStep {
        accepts_remote_launches: Some(true),
    }))
    .is_none());
}

#[tokio::test]
async fn module_presence_reads_a_hyphenated_module_id() {
    let database = board().await;
    mac(&database, "ready", Some(true), Some(Some(true))).await;
    assert!(module_presence(&database, "ready", MODULE)
        .await
        .unwrap()
        .is_some_and(|row| row.available));
    assert!(module_presence(&database, "ready", "not-a-module")
        .await
        .is_err());
}
