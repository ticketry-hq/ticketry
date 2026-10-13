//! Child-owned checkouts are observed through the public status query.
use super::*;

const DESCENDANT: &str = "60000000000000000000000000000004";

async fn child_checkout(fixture: &Fixture) {
    let path = fixture.directory.path().join("checkouts/child-owned");
    checkout(
        &fixture.repository_root,
        &path,
        "wt/child-owned",
        &fixture.base_commit,
    );
    let writer = Database::connect(format!(
        "sqlite:{}?mode=rw",
        fixture.directory.path().join("state.db").display()
    ))
    .await
    .expect("open fixture writer");
    writer
        .execute_unprepared(&format!(
            r#"
        INSERT INTO worktrees VALUES (
            '70000000000000000000000000000002', '{CHILD_TASK}', 'meml', '{PROJECT}',
            '{MODULE}', 882, '{repository}', '{path}', 'wt/child-owned',
            'main', '{base}', 'active', 0,
            '2026-08-01T00:00:00+00:00', '2026-08-01T00:00:00+00:00', NULL
        );
        INSERT INTO worktracker_issue (
            id, project_id, type, issue_type_id, parent_id, module_id, state_id,
            state_revision, name, sequence_id, is_archived, rank, description,
            workspace_tab_order, created_at, updated_at
        ) SELECT '{DESCENDANT}', project_id, type, issue_type_id, '{CHILD_TASK}',
            module_id, state_id, state_revision, 'Descendant', 884, is_archived,
            rank, description, workspace_tab_order, created_at, updated_at
          FROM worktracker_issue WHERE id = '{CHILD_TASK}';
    "#,
            repository = fixture.repository_root.display(),
            path = path.display(),
            base = fixture.base_commit
        ))
        .await
        .expect("seed child-owned checkout and descendant");
}

#[tokio::test]
async fn a_child_with_its_own_checkout_is_its_own_owner() {
    let fixture = fixture().await;
    index_worktree(&fixture, "active").await;
    child_checkout(&fixture).await;

    let child = fixture.worktree(CHILD_TASK).await;
    assert_eq!(
        child["top_level_task_id"],
        "60000000-0000-0000-0000-000000000002"
    );
    assert_eq!(child["is_shared"], false);
}

#[tokio::test]
async fn descendants_share_the_nearest_child_owned_checkout() {
    let fixture = fixture().await;
    index_worktree(&fixture, "active").await;
    child_checkout(&fixture).await;

    let descendant = fixture.worktree(DESCENDANT).await;
    assert_eq!(
        descendant["top_level_task_id"],
        "60000000-0000-0000-0000-000000000002"
    );
    assert_eq!(descendant["is_shared"], true);
}

#[tokio::test]
async fn descendants_without_an_intermediate_record_keep_the_top_level_owner() {
    let fixture = fixture().await;
    index_worktree(&fixture, "active").await;
    child_checkout(&fixture).await;
    let writer = Database::connect(format!(
        "sqlite:{}?mode=rw",
        fixture.directory.path().join("state.db").display()
    ))
    .await
    .expect("open fixture writer");
    writer
        .execute_unprepared(&format!(
            "DELETE FROM worktrees WHERE task_id = '{CHILD_TASK}'"
        ))
        .await
        .expect("remove intermediate owner record");

    for task in [CHILD_TASK, DESCENDANT] {
        let status = fixture.worktree(task).await;
        assert_eq!(
            status["top_level_task_id"],
            "60000000-0000-0000-0000-000000000001"
        );
        assert_eq!(status["is_shared"], true);
    }
    writer
        .execute_unprepared("DELETE FROM worktrees")
        .await
        .expect("remove all owner records");
    let absent = fixture.worktree(DESCENDANT).await;
    assert_eq!(
        absent["top_level_task_id"],
        "60000000-0000-0000-0000-000000000001"
    );
    assert_eq!(absent["is_shared"], true);
}
