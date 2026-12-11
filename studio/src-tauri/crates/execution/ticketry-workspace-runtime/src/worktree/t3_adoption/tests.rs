use std::path::Path;

use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use ticketry_entities::{status_event, worktree, BoardWorktreePresenceEntity as Presence};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{activate_board_sharing, ModuleLinkStore};

use crate::worktree::create::test_support::{git, repository};
use crate::{compact_uuid, refresh_workspace_presence, WorktreeCreateErrorCode};

use super::test_fixture::{add_checkout, Fixture};

fn operation_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[tokio::test]
async fn refuses_primary_module_foreign_detached_nested_and_stale_checkouts() {
    let fixture = Fixture::new().await;
    let preview = |path| fixture.operations.preview_t3_adoption(&fixture.task, path);
    assert!(preview(&fixture.repository).await.is_err());

    let checkout = fixture.checkout("linked");
    std::fs::create_dir(checkout.join("subdir")).unwrap();
    let subdir = checkout.join("subdir");
    assert!(preview(&subdir).await.is_err());
    assert!(fixture
        .operations
        .preview_t3_adoption(&fixture.child, &checkout)
        .await
        .is_err());
    ModuleLinkStore::new(fixture.db.clone())
        .set(&fixture.module, checkout.to_str().unwrap())
        .await
        .unwrap();
    assert!(preview(&checkout).await.is_err());
    assert!(preview(&fixture.repository).await.is_err());

    let detached = fixture.path("detached");
    add_checkout(&fixture.repository, &detached, &["--detach"]);
    assert!(preview(&detached).await.is_err());
    let foreign_repo = fixture.path("foreign");
    repository(&foreign_repo);
    let foreign = fixture.path("foreign-secondary");
    add_checkout(&foreign_repo, &foreign, &["-b", "t3/foreign"]);
    assert!(preview(&foreign).await.is_err());

    let stale = fixture.checkout("stale");
    std::fs::remove_dir_all(&stale).unwrap();
    assert!(preview(&stale).await.is_err());
    // Simulate an unrelated repository taking over the stale checkout path.
    repository(&stale);
    assert!(preview(&stale).await.is_err());
    assert!(worktree::Entity::find()
        .all(&fixture.db)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn confirmation_checks_head_and_serializes_checkout_ownership() {
    let fixture = Fixture::new().await;
    let checkout = fixture.checkout("contention");
    let operations = &fixture.operations;
    let stale = operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .unwrap();
    git(
        &["commit", "--allow-empty", "-m", "advance after preview"],
        &checkout,
    );
    let operation = operation_id();
    assert!(operations
        .adopt_t3_worktree(&fixture.task, &checkout, &stale, &operation)
        .await
        .is_err());
    assert!(fixture.journal.find(&operation).await.unwrap().is_none());

    let preview = operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .unwrap();
    let sibling_preview = operations
        .preview_t3_adoption(&fixture.sibling, &checkout)
        .await
        .unwrap();
    let sibling_operation = operation_id();
    let first = tokio::spawn({
        let operations = operations.clone();
        let task = fixture.task.clone();
        let checkout = checkout.clone();
        async move {
            operations
                .adopt_t3_worktree(&task, &checkout, &preview, &operation)
                .await
        }
    });
    let second = operations
        .adopt_t3_worktree(
            &fixture.sibling,
            &checkout,
            &sibling_preview,
            &sibling_operation,
        )
        .await;
    let first = first.await.unwrap();
    assert_ne!(first.is_ok(), second.is_ok());
    let rows = worktree::Entity::find().all(&fixture.db).await.unwrap();
    assert_eq!(rows.len(), 1);
    let other = fixture.checkout("available");
    assert!(operations
        .preview_t3_adoption(&rows[0].task_id, &other)
        .await
        .is_err());
    assert!(operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .is_err());
}

#[tokio::test]
async fn receipt_drives_path_free_presence_and_unlink_preserves_git() {
    let fixture = Fixture::new().await;
    activate_board_sharing(
        &fixture.db,
        "Adoption fixture",
        BoardPersonChoice::New {
            id: uuid::Uuid::new_v4(),
            name: "Fixture".to_owned(),
        },
    )
    .await
    .unwrap();
    let checkout = fixture.checkout("adoption");
    let dirty_file = checkout.join("README.md");
    let untracked = checkout.join("notes");
    std::fs::write(&dirty_file, "working draft").unwrap();
    std::fs::write(&untracked, "untracked draft").unwrap();
    let index = git(
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        &checkout,
    );
    let original_index = std::fs::read(index).unwrap();
    let listing = || git(&["worktree", "list", "--porcelain"], &fixture.repository);
    let original_listing = listing();
    let operations = &fixture.operations;
    let expected = operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .unwrap();
    let operation = operation_id();
    let view = operations
        .adopt_t3_worktree(&fixture.task, &checkout, &expected, &operation)
        .await
        .unwrap();
    assert!(view.adopted_from_t3 && view.dirty == Some(true));
    assert_eq!(view.path.as_deref(), checkout.to_str());
    assert_eq!(view.branch.as_deref(), Some(expected.branch.as_str()));
    let shared = operations
        .status_service()
        .status(&fixture.child)
        .await
        .unwrap();
    assert!(shared.is_shared && shared.adopted_from_t3);
    assert_eq!(
        operations
            .adopt_t3_worktree(&fixture.task, &checkout, &expected, &operation)
            .await
            .unwrap(),
        view
    );
    assert_eq!(
        operations
            .adopt_t3_worktree(&fixture.sibling, &checkout, &expected, &operation)
            .await
            .unwrap_err()
            .code(),
        WorktreeCreateErrorCode::OperationReplayMismatch
    );
    let row = worktree::Entity::find()
        .one(&fixture.db)
        .await
        .unwrap()
        .unwrap();
    operations.create().reconciler().reconcile().await.unwrap();
    operations.discard().reconciler().reconcile().await.unwrap();
    let receipt = fixture.journal.find(&operation).await.unwrap().unwrap();
    let result = receipt.result().unwrap();
    assert_eq!(result["worktreeId"], row.id);
    assert_eq!(result["origin"], "t3");
    assert_eq!(result["adopted"], true);
    assert!(!receipt.intent.contains(&expected.checkout_path));
    assert!(!result.to_string().contains(&expected.checkout_path));

    refresh_workspace_presence(&fixture.db).await.unwrap();
    let presence = Presence::find().one(&fixture.db).await.unwrap().unwrap();
    assert_eq!(presence.worktree_id, row.id);
    assert_eq!(presence.origin.as_deref(), Some("t3"));
    assert_eq!(
        presence.head_commit.as_deref(),
        Some(expected.head.as_str())
    );
    assert_eq!(presence.branch.as_deref(), Some(expected.branch.as_str()));
    assert!(operations
        .discard()
        .discard(&fixture.task, &operation_id())
        .await
        .is_err());
    assert!(operations
        .discard()
        .cleanup(&fixture.task, &operation_id(), true)
        .await
        .is_err());
    assert!(operations
        .unlink_t3_worktree(&fixture.child, &operation_id())
        .await
        .is_err());
    assert_eq!(listing(), original_listing);

    let unlink = operation_id();
    run_in_checkout(&fixture, &checkout).await;
    assert!(operations
        .unlink_t3_worktree(&fixture.task, &unlink)
        .await
        .is_err());
    assert!(fixture.journal.find(&unlink).await.unwrap().is_none());
    fixture
        .db
        .execute_unprepared("UPDATE agent_runs SET ended_at = CURRENT_TIMESTAMP")
        .await
        .unwrap();
    let view = operations
        .unlink_t3_worktree(&fixture.task, &unlink)
        .await
        .unwrap();
    assert_eq!(view.kind, "none");
    assert!(!view.adopted_from_t3);
    assert_eq!(
        operations
            .unlink_t3_worktree(&fixture.task, &unlink)
            .await
            .unwrap(),
        view
    );
    assert_eq!(
        std::fs::read_to_string(dirty_file).unwrap(),
        "working draft"
    );
    assert_eq!(
        std::fs::read_to_string(untracked).unwrap(),
        "untracked draft"
    );
    assert_eq!(listing(), original_listing);
    let index = git(
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        &checkout,
    );
    assert_eq!(std::fs::read(index).unwrap(), original_index);
    refresh_workspace_presence(&fixture.db).await.unwrap();
    let absence = Presence::find().one(&fixture.db).await.unwrap().unwrap();
    assert!(!absence.available);
    assert_eq!(absence.origin, None);
    let facts = status_event::Entity::find()
        .filter(status_event::Column::SubjectId.eq(&row.id))
        .all(&fixture.db)
        .await
        .unwrap();
    assert_eq!(
        facts.len(),
        2,
        "exact retries must publish one fact per action"
    );
    assert!(facts
        .iter()
        .any(|fact| fact.event_kind == "worktree.changed"));
    assert!(facts
        .iter()
        .any(|fact| fact.event_kind == "worktree.deleted"));
}

async fn run_in_checkout(fixture: &Fixture, checkout: &Path) {
    use sea_orm::{ActiveModelTrait, ActiveValue::Set};
    use ticketry_entities::agent_run;

    let subdir = checkout.join("subdir");
    std::fs::create_dir(&subdir).unwrap();
    agent_run::ActiveModel {
        id: Set(compact_uuid(&operation_id())),
        issue_id: Set(compact_uuid(&fixture.child)),
        cwd: Set(Some(subdir.display().to_string())),
        status: Set("running".to_owned()),
        started_at: Set("2026-12-11T12:00:00Z".to_owned()),
        scope: Set("task".to_owned()),
        ..Default::default()
    }
    .insert(&fixture.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn destructive_operations_refuse_when_the_adoption_receipt_cannot_be_read() {
    let fixture = Fixture::new().await;
    let operations = &fixture.operations;
    let checkout = fixture.checkout("protected");
    let expected = operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .unwrap();
    operations
        .adopt_t3_worktree(&fixture.task, &checkout, &expected, &operation_id())
        .await
        .unwrap();
    fixture
        .db
        .execute_unprepared(
            "ALTER TABLE workspace_operations RENAME COLUMN result_summary TO unreadable_result",
        )
        .await
        .unwrap();
    assert!(operations
        .discard()
        .discard(&fixture.task, &operation_id())
        .await
        .is_err());
    assert!(operations
        .discard()
        .cleanup(&fixture.task, &operation_id(), true)
        .await
        .is_err());
    assert_eq!(git(&["rev-parse", "HEAD"], &checkout), expected.head);
    assert_eq!(
        git(&["branch", "--show-current"], &checkout),
        expected.branch
    );
    assert!(worktree::Entity::find()
        .one(&fixture.db)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn adoption_rolls_back_its_receipt_and_index_when_the_fact_fails() {
    let fixture = Fixture::new().await;
    let checkout = fixture.checkout("atomic");
    let operations = &fixture.operations;
    let preview = operations
        .preview_t3_adoption(&fixture.task, &checkout)
        .await
        .unwrap();
    let operation = operation_id();
    fixture
        .db
        .execute_unprepared(
            "CREATE TRIGGER refuse_worktree_fact BEFORE INSERT ON runs_status_events
         WHEN NEW.event_kind = 'worktree.changed'
         BEGIN SELECT RAISE(ABORT, 'fixture outbox failure'); END",
        )
        .await
        .unwrap();
    assert!(operations
        .adopt_t3_worktree(&fixture.task, &checkout, &preview, &operation)
        .await
        .is_err());
    assert!(fixture.journal.find(&operation).await.unwrap().is_none());
    assert!(worktree::Entity::find()
        .one(&fixture.db)
        .await
        .unwrap()
        .is_none());
    fixture
        .db
        .execute_unprepared("DROP TRIGGER refuse_worktree_fact")
        .await
        .unwrap();
    assert!(
        operations
            .adopt_t3_worktree(&fixture.task, &checkout, &preview, &operation)
            .await
            .unwrap()
            .adopted_from_t3
    );
}
