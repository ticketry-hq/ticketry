use super::super::board_commands::move_code::{ConfirmedBy, MoveCodeScope};
use super::super::board_move_destination::FinishMove;
use super::*;
use ticketry_runs::BoardChatMoveEndpoint;

fn plan() -> SourceMovePlan {
    let id = || Uuid::new_v4().simple().to_string();
    SourceMovePlan {
        permit: ConfirmedMoveCode {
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
            confirmed_by: ConfirmedBy::Destination,
        },
        code: None,
        source: Some(SourceChat {
            thread_id: "original-thread".into(),
            workflow_chat: true,
        }),
        receipt: None,
    }
}

#[test]
fn only_the_exact_fresh_destination_receipt_authorizes_source_settlement() {
    let plan = plan();
    let permit = &plan.permit;
    let source = plan.source.as_ref().unwrap();
    let finish = FinishMove {
        permit: permit.clone(),
        source_thread_id: source.thread_id.clone(),
        workflow_chat: source.workflow_chat,
    };
    let receipt = BoardChatMove {
        operation_id: Uuid::parse_str(&permit.scope.operation_id).unwrap(),
        issue_id: permit.scope.task_id.clone(),
        source: BoardChatMoveEndpoint {
            mac_id: permit.source_mac.clone(),
            run_id: permit.scope.source_run_id.clone(),
            environment_id: permit.source_environment.clone(),
            thread_id: source.thread_id.clone(),
        },
        destination: BoardChatMoveEndpoint {
            mac_id: permit.destination_mac.clone(),
            run_id: finish.destination_run_id().unwrap(),
            environment_id: permit.destination_environment.clone(),
            thread_id: "fresh-thread".into(),
        },
        workflow_chat: source.workflow_chat,
    };
    assert!(accepts_receipt(&plan, &receipt));
    let mut wrong = receipt.clone();
    wrong.destination.thread_id = source.thread_id.clone();
    assert!(!accepts_receipt(&plan, &wrong));
    let mut wrong = receipt.clone();
    wrong.destination.run_id = Uuid::new_v4().simple().to_string();
    assert!(!accepts_receipt(&plan, &wrong));
    let mut wrong = receipt.clone();
    wrong.workflow_chat = false;
    assert!(!accepts_receipt(&plan, &wrong));
    let mut wrong = receipt.clone();
    wrong.source.thread_id = "unrelated-original-thread".into();
    assert!(!accepts_receipt(&plan, &wrong));

    let directory = tempfile::tempdir().unwrap();
    let plan = SourceMovePlan {
        receipt: Some(receipt.clone()),
        ..plan
    };
    let journal = SourceMoveJournal::lock(directory.path(), &plan.permit).unwrap();
    journal.save(&plan).unwrap();
    journal.save_unretired(&plan).unwrap();
    journal.clear().unwrap();
    drop(journal);
    let reopened = SourceMoveJournal::lock(directory.path(), &plan.permit).unwrap();
    assert!(reopened.load(&plan.permit).unwrap().is_none());
    let saved = reopened.load_unretired(&plan.permit).unwrap().unwrap();
    assert_eq!(saved.receipt.as_ref(), Some(&receipt));
    let mut reassigned = plan.permit;
    reassigned.scope.requester_person_id = Uuid::new_v4().to_string();
    assert!(reopened.load_unretired(&reassigned).is_err());
}

#[test]
fn retry_journal_binds_exact_git_transfer_and_excludes_other_moves() {
    let directory = tempfile::tempdir().unwrap();
    let plan = plan();
    let transfer = ticketry_workspace_runtime::MoveCodeTransfer {
        operation_id: plan.permit.scope.operation_id.clone(),
        task_id: plan.permit.scope.task_id.clone(),
        branch: "ticket/branch".into(),
        commit: "c".repeat(40),
        expected: Default::default(),
    };
    {
        let journal = SourceMoveJournal::lock(directory.path(), &plan.permit).unwrap();
        journal.save(&plan).unwrap();
        journal.bind_transfer(&plan.permit, &transfer).unwrap();
    }
    let journal = SourceMoveJournal::lock(directory.path(), &plan.permit).unwrap();
    assert_eq!(
        journal.bound_transfer(&plan.permit).unwrap(),
        Some(transfer.clone())
    );
    journal.bind_transfer(&plan.permit, &transfer).unwrap();
    let different_code = ticketry_workspace_runtime::MoveCodeTransfer {
        commit: "d".repeat(40),
        ..transfer
    };
    assert!(journal
        .bind_transfer(&plan.permit, &different_code)
        .is_err());
    let mut other_move = plan.permit;
    other_move.scope.operation_id = Uuid::new_v4().simple().to_string();
    assert!(journal.load(&other_move).is_err());
    journal.clear().unwrap();
    assert!(journal.load(&other_move).unwrap().is_none());
    assert!(journal.bound_transfer(&other_move).unwrap().is_none());
}
