use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_settings::{assign_board_person, BoardPersonChoice};
use ticketry_work_management::{
    grant_join_numbers, join_shared_board, prepare_board_join_offer, JoinBoardRequest,
};

use super::{
    baseline,
    board_people::{prompt, set_prompt},
    edit, sync, BoardBackend, BoardLink,
};

#[tokio::test]
async fn a_failed_join_offer_rolls_back_the_number_grant_and_snapshot_pin() {
    let (source, module, _) = baseline().await;
    let joining = BoardBackend::start(1_000).await;
    let peer = BoardBackend::joined_from(&source, 900).await;
    source.install_sync(&[&peer]).await;
    sync(&source, &peer, &mut BoardLink::new()).await;
    edit(&source, &module, Some("Change to export"), None).await;
    let corrupted = source
        .database()
        .execute_unprepared("UPDATE board_sync_changes SET fields = 'null'")
        .await
        .unwrap();
    assert!(corrupted.rows_affected() > 0);

    let error = prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("invalid durable board change"));
    let residue = source
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_join_pins WHERE peer_id = ?
             UNION ALL SELECT 1 FROM board_sync_join_fences WHERE joiner_id = ?
             UNION ALL SELECT 1 FROM board_number_bands WHERE owner_mac = ?
             UNION ALL SELECT 1 FROM board_number_grants WHERE grant_id = ?",
            [
                joining.mac_id().into(),
                joining.mac_id().into(),
                joining.mac_id().into(),
                joining.mac_id().into(),
            ],
        ))
        .await
        .unwrap();
    assert!(residue.is_none());
}

#[tokio::test]
async fn reclaims_superseded_payloads_only_after_each_peer_and_pending_join_catch_up() {
    let (mut source, module, _) = baseline().await;
    let alice = assign_board_person(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Alice"),
    )
    .await
    .unwrap();
    let first = BoardBackend::joined_from(&source, 1_000).await;
    let lagging = BoardBackend::joined_from(&source, 1_100).await;
    source.install_sync(&[&first, &lagging]).await;
    for peer in [&first, &lagging] {
        assign_board_person(
            peer.database(),
            "Peer",
            BoardPersonChoice::Existing(alice.person_id.clone()),
        )
        .await
        .unwrap();
        sync(&source, peer, &mut BoardLink::new()).await;
    }

    set_prompt(&source, "Preference before snapshot").await;
    set_folder_available(&source, &module, true).await;
    let pending = BoardBackend::start(1_200).await;
    let numbers = grant_join_numbers(source.database(), pending.mac_id(), pending.mac_id())
        .await
        .unwrap();
    let snapshot = ticketry_board_sync::snapshot_for_join(source.database(), pending.mac_id())
        .await
        .unwrap();

    set_prompt(&source, "Preference to reclaim").await;
    set_prompt(&source, "Preference to retain").await;
    set_folder_available(&source, &module, false).await;
    set_folder_available(&source, &module, true).await;
    edit(&source, &module, Some("Previous title"), None).await;
    edit(&source, &module, Some("Current title"), None).await;
    let old_changes = source
        .database()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT change_id FROM board_sync_changes
             WHERE (table_name = 'app_settings' AND row_json LIKE '%Preference to reclaim%')
                OR sequence = (
                    SELECT MAX(sequence) FROM board_sync_changes
                     WHERE table_name = 'board_module_folder_presence'
                       AND mac_id = ? AND json_extract(row_json,'$.module_id') = ?
                       AND json_extract(row_json,'$.available') = 0
                )
             ORDER BY sequence",
            [source.mac_id().into(), module.as_str().into()],
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "change_id").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(old_changes.len(), 2);
    for _ in 0..3 {
        sync(&source, &first, &mut BoardLink::new()).await;
    }
    for change in &old_changes {
        assert!(!has_replay_receipt(&source, change).await);
    }
    for _ in 0..3 {
        sync(&source, &lagging, &mut BoardLink::new()).await;
    }
    for change in &old_changes {
        assert!(
            !has_replay_receipt(&source, change).await,
            "pending join still holds its fence"
        );
    }

    source.restart().await;
    join_shared_board(
        pending.database(),
        JoinBoardRequest {
            data_directory: pending.data_directory(),
            joining_mac_id: pending.mac_id(),
            authenticated_peer: source.mac_id(),
            snapshot: &snapshot,
            numbers: &numbers,
            mac_name: "Preparing to join",
            person: BoardPersonChoice::Existing(alice.person_id.clone()),
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        prompt(&pending).await["initial_prompt"],
        "Preference before snapshot"
    );
    for _ in 0..3 {
        sync(&source, &pending, &mut BoardLink::new()).await;
    }
    assert_eq!(
        prompt(&pending).await["initial_prompt"],
        "Preference to retain"
    );
    assert!(folder_available(&pending, &source, &module).await);
    for change in &old_changes {
        assert!(has_replay_receipt(&source, change).await);
    }
    let history_input = source
        .database()
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_changes
             WHERE table_name = 'worktracker_issue' AND json_extract(row_json,'$.name') = 'Previous title'",
        ))
        .await
        .unwrap();
    assert!(history_input.is_some());

    let late = BoardBackend::start(1_300).await;
    super::join::join(&source, &late, &alice.person_id).await;
    assert_eq!(
        prompt(&late).await["initial_prompt"],
        "Preference to retain"
    );
    for change in &old_changes {
        assert!(has_replay_receipt(&late, change).await);
    }

    for _ in 0..2 {
        sync(&source, &late, &mut BoardLink::new()).await;
    }

    // The lagging Mac's independent journal can still relay this change.
    sync(&lagging, &late, &mut BoardLink::new()).await;
    assert_eq!(
        prompt(&late).await["initial_prompt"],
        "Preference to retain"
    );
    assert!(folder_available(&late, &source, &module).await);
    for change in old_changes {
        let relayed = late
            .database()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM board_sync_changes WHERE change_id = ?",
                [change.into()],
            ))
            .await
            .unwrap();
        assert!(relayed.is_none());
    }
}

async fn has_replay_receipt(board: &BoardBackend, id: &str) -> bool {
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_replay_receipts WHERE change_id = ?",
            [id.into()],
        ))
        .await
        .unwrap()
        .is_some()
}

async fn set_folder_available(board: &BoardBackend, module: &str, available: bool) {
    board
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_module_folder_presence(board_mac_id,module_id,available)
             VALUES (?,?,?)
             ON CONFLICT(board_mac_id,module_id) DO UPDATE SET available = excluded.available",
            [board.mac_id().into(), module.into(), available.into()],
        ))
        .await
        .unwrap();
}

async fn folder_available(board: &BoardBackend, owner: &BoardBackend, module: &str) -> bool {
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT available FROM board_module_folder_presence WHERE board_mac_id = ? AND module_id = ?",
            [owner.mac_id().into(), module.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "available")
        .unwrap()
}
