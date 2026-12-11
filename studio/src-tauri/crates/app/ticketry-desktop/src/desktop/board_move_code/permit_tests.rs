use std::os::unix::fs::{symlink, PermissionsExt};

use ticketry_workspace_runtime::MoveDestination;

use super::*;
use crate::desktop::board_commands::move_code::MoveCodeScope;

fn permit(confirmed_by: ConfirmedBy) -> ConfirmedMoveCode {
    let id = || Uuid::new_v4().simple().to_string();
    ConfirmedMoveCode {
        scope: MoveCodeScope {
            operation_id: id(),
            task_id: id(),
            source_run_id: id(),
            requester_person_id: id(),
        },
        source_mac: id(),
        source_environment: "source-environment".into(),
        destination_mac: id(),
        destination_environment: "destination-environment".into(),
        confirmed_by,
    }
}

fn transfer(permit: &ConfirmedMoveCode) -> MoveCodeTransfer {
    MoveCodeTransfer {
        operation_id: permit.scope.operation_id.clone(),
        task_id: permit.scope.task_id.clone(),
        branch: "test-branch".into(),
        commit: "a".repeat(40),
        expected: MoveDestination {
            module_folder: true,
            repository: Some("b".repeat(64)),
            ..Default::default()
        },
    }
}

#[test]
fn binds_one_exact_transfer_and_replays_its_applied_receipt_after_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let permit = permit(ConfirmedBy::Destination);
    let transfer = transfer(&permit);
    let store = MoveCodePermitStore::new(directory.path());
    assert!(store.bind_transfer(&permit, &transfer).is_err());
    store.record_local_move_here(&permit).unwrap();
    assert!(store.applied_transfer(&permit).unwrap().is_none());
    assert!(matches!(
        store.transfer_state(&permit, &transfer),
        Ok(TransferState::Unbound)
    ));
    assert!(store.mark_applied(&permit, &transfer).is_err());
    store.bind_transfer(&permit, &transfer).unwrap();

    let reopened = MoveCodePermitStore::new(directory.path());
    assert_eq!(
        reopened.load(&permit.scope.operation_id).unwrap(),
        Some(permit.clone())
    );
    assert!(matches!(
        reopened.transfer_state(&permit, &transfer),
        Ok(TransferState::Bound)
    ));
    let conflict = MoveCodeTransfer {
        commit: "c".repeat(40),
        ..transfer.clone()
    };
    assert!(reopened.bind_transfer(&permit, &conflict).is_err());
    assert!(reopened.transfer_state(&permit, &conflict).is_err());
    reopened.mark_applied(&permit, &transfer).unwrap();
    assert_eq!(
        reopened.applied_transfer(&permit).unwrap(),
        Some(transfer.clone())
    );

    let reopened = MoveCodePermitStore::new(directory.path());
    assert!(matches!(
        reopened.transfer_state(&permit, &transfer),
        Ok(TransferState::Applied)
    ));
    reopened.record_local_move_here(&permit).unwrap();
    reopened.bind_transfer(&permit, &transfer).unwrap();
    reopened.mark_applied(&permit, &transfer).unwrap();
    assert_eq!(fs::read_dir(&reopened.folder).unwrap().count(), 3);
    for entry in fs::read_dir(&reopened.folder).unwrap() {
        assert_eq!(
            entry.unwrap().metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn send_to_requires_the_exact_source_acknowledgement_and_cannot_replace_an_intent() {
    let directory = tempfile::tempdir().unwrap();
    let store = MoveCodePermitStore::new(directory.path());
    let permit = permit(ConfirmedBy::Source);
    assert!(SourceMoveAcknowledgement::from_authenticated_prepare(
        permit.clone(),
        "other-mac",
        &permit.source_environment,
    )
    .is_err());
    assert!(SourceMoveAcknowledgement::from_authenticated_prepare(
        permit.clone(),
        &permit.source_mac,
        "other-environment",
    )
    .is_err());
    let acknowledgement = SourceMoveAcknowledgement::from_authenticated_prepare(
        permit.clone(),
        &permit.source_mac,
        &permit.source_environment,
    )
    .unwrap();
    for conflict in [
        ConfirmedMoveCode {
            source_environment: "changed-source".into(),
            ..permit.clone()
        },
        ConfirmedMoveCode {
            destination_environment: "changed-destination".into(),
            ..permit.clone()
        },
        ConfirmedMoveCode {
            confirmed_by: ConfirmedBy::Destination,
            ..permit.clone()
        },
    ] {
        assert!(store
            .record_acknowledged_send_to(&conflict, &acknowledgement)
            .is_err());
    }
    assert!(store.record_local_move_here(&permit).is_err());
    assert!(store.load(&permit.scope.operation_id).unwrap().is_none());
    store
        .record_acknowledged_send_to(&permit, &acknowledgement)
        .unwrap();
    store
        .record_acknowledged_send_to(&permit, &acknowledgement)
        .unwrap();
    assert!(store
        .record_local_move_here(&ConfirmedMoveCode {
            confirmed_by: ConfirmedBy::Destination,
            ..permit.clone()
        })
        .is_err());
}

#[test]
fn refuses_nonprivate_symlinked_oversized_and_renamed_records() {
    let directory = tempfile::tempdir().unwrap();
    let store = MoveCodePermitStore::new(directory.path());
    let permit = permit(ConfirmedBy::Destination);
    store.record_local_move_here(&permit).unwrap();
    let original = store.path(&permit.scope.operation_id, "permit").unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(store.load(&permit.scope.operation_id).is_err());
    fs::set_permissions(&original, fs::Permissions::from_mode(0o600)).unwrap();
    let other = Uuid::new_v4().simple().to_string();
    let renamed = store.path(&other, "permit").unwrap();
    fs::rename(&original, &renamed).unwrap();
    assert!(store.load(&other).is_err());
    symlink(&renamed, &original).unwrap();
    assert!(store.load(&permit.scope.operation_id).is_err());
    assert!(store.record_local_move_here(&permit).is_err());
    fs::write(&renamed, vec![b' '; (MAX_RECORD_BYTES + 1) as usize]).unwrap();
    assert!(store.load(&other).is_err());
    assert!(store.load("../permit").is_err());
}
