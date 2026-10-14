//! Recovery must not reinterpret a recorded detached commit as a later branch.
use sea_orm::{ConnectionTrait, Database, Schema};
use sha2::{Digest, Sha256};
use std::{path::Path, process::Command};
use ticketry_entities::{project, worktree};
use ticketry_work_management::{
    create_module_link_test_link, create_module_link_test_module, install_module_link_test_schema,
};
use ticketry_workspace_runtime::{
    install_workspace_operations, RepositoryLocks, WorkspaceOperationIntent,
    WorkspaceOperationJournal, WorkspaceOperationKind, WorktreeCreateService,
};

const MODULE: &str = "20000000000000000000000000002970";
const TASK: &str = "60000000000000000000000000002970";

fn git(repo: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[tokio::test]
async fn prepared_detached_run_refuses_recovery_without_guessing_the_later_branch() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path().join("repo");
    let checkouts = directory.path().join("checkouts");
    std::env::set_var("MUXED_WORKTREES_DIR", &checkouts);
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.name", "Fixture"]);
    git(&repo, &["config", "user.email", "fixture@ticketry.invalid"]);
    std::fs::write(repo.join("base"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "base"]);
    let base = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "--detach", &base]);

    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared("PRAGMA foreign_keys=OFF")
        .await
        .unwrap();
    install_module_link_test_schema(&database).await;
    create_module_link_test_module(&database, MODULE, "Detached base module").await;
    create_module_link_test_link(&database, MODULE, repo.to_str().unwrap()).await;
    let backend = database.get_database_backend();
    for table in [
        Schema::new(backend).create_table_from_entity(project::Entity),
        Schema::new(backend).create_table_from_entity(worktree::Entity),
    ] {
        database.execute_raw(backend.build(&table)).await.unwrap();
    }
    database
        .execute_unprepared(&format!(
        "INSERT INTO worktracker_issue (id,project_id,type,parent_id,module_id,name,sequence_id) \
         VALUES ('{TASK}','{MODULE}','task','{MODULE}','{MODULE}','Detached child',2970);"
    ))
        .await
        .unwrap();
    install_workspace_operations(&database).await.unwrap();
    let journal = WorkspaceOperationJournal::new(database.clone());
    let creator =
        WorktreeCreateService::new(database, journal.clone(), None, RepositoryLocks::shared());
    let operation = uuid::Uuid::new_v4().to_string();

    // The process died after recording a detached origin, before any Git effect.
    journal.prepare(WorkspaceOperationIntent {
        operation_id: operation.clone(),
        kind: WorkspaceOperationKind::WorktreeCreate,
        intent_version: 2,
        resource_key: format!("worktree/{TASK}"),
        payload: serde_json::json!({
            "taskId": TASK,
            "ephemeral": true,
            "branch": "wt/CODIN-2970-detached-child",
            "checkoutName": "CODIN-2970-detached-child",
            "repositoryDigest": format!("{:x}", Sha256::digest(repo.canonicalize().unwrap().to_string_lossy().as_bytes())),
            "baseRef": base,
            "baseCommit": base,
        }),
    }).await.unwrap();
    let original = journal.find(&operation).await.unwrap().unwrap();
    // A later named checkout cannot change that recorded destination identity.
    git(&repo, &["switch", "-c", "later-base"]);
    let before_worktrees = git(&repo, &["worktree", "list", "--porcelain"]);
    let before_refs = git(&repo, &["show-ref"]);
    creator.reconciler().reconcile().await.unwrap();
    let recovered = journal.find(&operation).await.unwrap().unwrap();
    assert_eq!(recovered.state, "conflicted");
    assert_eq!(
        recovered.last_error_code.as_deref(),
        Some("worktree_operation_invalid")
    );
    let explanation = recovered.last_error_message.unwrap().to_lowercase();
    assert!(explanation.contains("detached head"), "{explanation}");
    assert!(explanation.contains("named branch"), "{explanation}");
    assert_eq!(recovered.intent, original.intent);
    assert_eq!(
        git(&repo, &["worktree", "list", "--porcelain"]),
        before_worktrees
    );
    assert_eq!(git(&repo, &["show-ref"]), before_refs);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    assert!(!checkouts.exists());
    assert_eq!(
        creator.status_service().status(TASK).await.unwrap().kind,
        "none"
    );
}
