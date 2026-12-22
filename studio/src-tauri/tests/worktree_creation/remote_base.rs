//! A ticket starts from the remote's latest default branch, not from whatever
//! the module checkout happens to have.

use super::*;

const MERGE_PREVIEW: &str = r#"query($taskId: String!) {
  worktree_merge_preview(task_id: $taskId) { destination_branch requires_destination_selection }
}"#;

/// Publish `main` to a bare remote, then advance the remote from elsewhere.
fn remote_one_commit_ahead(fixture: &Fixture) -> String {
    let bare = fixture.directory.path().join("origin.git");
    let bare = bare.to_str().expect("a UTF-8 path");
    let teammate = fixture.directory.path().join("teammate");
    let repository = &fixture.repository_root;
    git(&["init", "--bare", "-b", "main", bare], repository);
    git(&["remote", "add", "origin", bare], repository);
    git(&["push", "--set-upstream", "origin", "main"], repository);
    git(&["clone", bare, teammate.to_str().unwrap()], repository);
    write(&teammate.join("teammate.md"), "merged elsewhere\n");
    git(&["add", "."], &teammate);
    git(&["commit", "-m", "merged elsewhere"], &teammate);
    git(&["push", "origin", "main"], &teammate);
    git(&["rev-parse", "HEAD"], &teammate)
}

#[tokio::test]
async fn a_ticket_starts_from_the_latest_remote_main_whatever_is_checked_out() {
    let fixture = fixture().await;
    let latest = remote_one_commit_ahead(&fixture);
    git(&["switch", "-c", "unrelated"], &fixture.repository_root);
    write(&fixture.repository_root.join("unrelated.md"), "unpushed\n");
    git(&["add", "."], &fixture.repository_root);
    git(&["commit", "-m", "unrelated"], &fixture.repository_root);

    let created = fixture
        .created(PARENT_TASK, &uuid::Uuid::new_v4().to_string())
        .await;

    let checkout = PathBuf::from(created["path"].as_str().expect("a checkout path"));
    assert_eq!(git(&["rev-parse", "HEAD"], &checkout), latest);
    assert!(!checkout.join("unrelated.md").exists());
    let rows = fixture.rows().await;
    assert_eq!(rows[0].base_branch, "main");
    assert_eq!(rows[0].base_commit, latest);
    // Local `main` was not moved, and its lag is not reported as ticket work.
    assert_eq!(
        git(&["rev-parse", "main"], &fixture.repository_root),
        fixture.base_commit
    );
    assert_eq!(
        (&created["ahead"], &created["behind"]),
        (&0.into(), &0.into())
    );

    // The lagging local branch is still the recognised merge destination.
    let preview = fixture
        .execute(MERGE_PREVIEW, serde_json::json!({ "taskId": PARENT_TASK }))
        .await;
    assert_eq!(
        preview["data"]["worktree_merge_preview"]["destination_branch"], "main",
        "{preview}"
    );
}

#[tokio::test]
async fn an_unreachable_remote_creates_nothing_and_can_be_retried() {
    let fixture = fixture().await;
    let latest = remote_one_commit_ahead(&fixture);
    let bare = fixture.directory.path().join("origin.git");
    let away = fixture.directory.path().join("away.git");
    std::fs::rename(&bare, &away).expect("take the remote away");
    let operation = uuid::Uuid::new_v4().to_string();

    let refused = fixture.create(PARENT_TASK, &operation).await;

    assert!(
        refused["errors"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("could not be fetched")),
        "{refused}"
    );
    assert!(fixture.rows().await.is_empty());
    assert!(fixture.operations().await.is_empty());

    std::fs::rename(&away, &bare).expect("bring the remote back");
    fixture.created(PARENT_TASK, &operation).await;
    assert_eq!(fixture.rows().await[0].base_commit, latest);
}
