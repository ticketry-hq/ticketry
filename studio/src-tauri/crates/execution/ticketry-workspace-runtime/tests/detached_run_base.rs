//! Detached campaign bases are refused before launch; explicit recovery reaches Merge.
use sea_orm::{ConnectionTrait, Database, Schema};
use std::{path::Path, process::Command};
use ticketry_entities::{project, worktree};
use ticketry_work_management::{
    create_module_link_test_link, create_module_link_test_module, install_module_link_test_schema,
};
use ticketry_workspace_runtime::{
    install_workspace_operations, RepositoryLocks, RunWorktreeIntegrationService,
    WorkspaceOperationJournal, WorktreeCreateService,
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
async fn detached_run_creation_has_no_effect_and_explicit_branch_recovery_reaches_merge() {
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
    let before_worktrees = git(&repo, &["worktree", "list", "--porcelain"]);
    let before_refs = git(&repo, &["show-ref"]);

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

    let refusal = match creator.create_run(TASK, &operation).await {
        Err(error) => error,
        Ok(_) => panic!("A detached campaign base must be refused before creating its checkout"),
    };
    assert_eq!(refusal.code_str(), "worktree_operation_invalid");
    let explanation = refusal.to_string().to_lowercase();
    assert!(explanation.contains("detached head"), "{explanation}");
    assert!(explanation.contains("named branch"), "{explanation}");
    assert_eq!(
        git(&repo, &["worktree", "list", "--porcelain"]),
        before_worktrees
    );
    assert_eq!(git(&repo, &["show-ref"]), before_refs);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    assert!(
        !checkouts.exists(),
        "Refusal must not create a checkout directory"
    );
    assert_eq!(
        creator.status_service().status(TASK).await.unwrap().kind,
        "none"
    );
    assert!(journal.find(&operation).await.unwrap().is_none());

    // The caller explicitly selects the destination before retry; no guessed branch.
    git(&repo, &["switch", "-c", "campaign-base"]);
    let created = creator.create_run(TASK, &operation).await.unwrap();
    assert_eq!(created.status.base_branch.as_deref(), Some("campaign-base"));
    assert_eq!(created.status.base_commit.as_deref(), Some(base.as_str()));
    let child = Path::new(created.status.path.as_ref().unwrap());
    std::fs::write(child.join("delivered"), "campaign result\n").unwrap();
    git(child, &["add", "."]);
    git(child, &["commit", "-m", "deliver result"]);
    let record = journal.find(&operation).await.unwrap().unwrap();
    let result = record.result().unwrap();
    let worktree_id = result["worktreeId"].as_str().unwrap();
    let merge = RunWorktreeIntegrationService::new(creator.status_service().clone());
    let merge_base = merge.base_tip(worktree_id).await.unwrap();
    assert_eq!(merge_base, base);
    let verified = merge.verify(worktree_id, &merge_base).await.unwrap();
    let integrated = merge
        .integrate(&uuid::Uuid::new_v4().to_string(), &verified)
        .await
        .unwrap();
    assert_eq!(
        integrated.integrated_range,
        format!("{base}..{}", verified.child_tip)
    );
    assert_eq!(
        git(&repo, &["rev-parse", "campaign-base"]),
        verified.child_tip
    );
    assert_eq!(git(&repo, &["rev-parse", "main"]), base);
    assert_eq!(
        std::fs::read_to_string(repo.join("delivered")).unwrap(),
        "campaign result\n"
    );
}
