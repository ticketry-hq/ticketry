//! Post-integration status through the public read service over real Git.
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, Schema};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use ticketry_entities::{issue, stage_pipeline_run, stage_pipeline_step_attempt, worktree};
use ticketry_workspace_runtime::WorktreeStatusService;

const TASK: &str = "60000000000000000000000000000001";
fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}
struct Fixture {
    _directory: tempfile::TempDir,
    checkout: PathBuf,
    database: DatabaseConnection,
    base: String,
}
impl Fixture {
    #[allow(dead_code)]
    async fn record_merge(&self) {
        self.database.execute_unprepared(&format!(r#"
            INSERT INTO stage_pipeline_runs (id,decision_id,issue_id,issue_type_id,state_id,workflow_revision,worktree_id,checkout_path,launch_configuration,pipeline_snapshot,status,current_step_index,created_at,updated_at)
            VALUES ('pipeline','decision','{TASK}','type','state',1,'worktree','{}','{{}}','[]','succeeded',0,'now','now');
            INSERT INTO stage_pipeline_step_attempts (id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at,merge_phase,integrated_range)
            VALUES ('merge','pipeline','merge',0,1,'merge','merge','passed','now','now','integrated','{}..{}');
        "#, self.checkout.display(), self.base, self.base)).await.unwrap();
    }
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let repo = directory.path().join("repo");
        let checkout = directory.path().join("run");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        git(&repo, &["config", "user.email", "fixture@ticketry.invalid"]);
        std::fs::write(repo.join("base.md"), "base\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-m", "base"]);
        let base = git(&repo, &["rev-parse", "HEAD"]);
        git(
            &repo,
            &["worktree", "add", "-b", "run", checkout.to_str().unwrap()],
        );
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared("PRAGMA foreign_keys=OFF")
            .await
            .unwrap();
        let backend = database.get_database_backend();
        for table in [
            Schema::new(backend).create_table_from_entity(issue::Entity),
            Schema::new(backend).create_table_from_entity(worktree::Entity),
            Schema::new(backend).create_table_from_entity(stage_pipeline_run::Entity),
            Schema::new(backend).create_table_from_entity(stage_pipeline_step_attempt::Entity),
        ] {
            database.execute_raw(backend.build(&table)).await.unwrap();
        }
        database.execute_unprepared(&format!(r#"
            INSERT INTO worktracker_issue (id,project_id,type,issue_type_id,state_revision,name,sequence_id,is_archived,rank,description,workspace_tab_order,created_at,updated_at)
            VALUES ('{TASK}','project','task','type',1,'Child',2825,0,'a','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
            INSERT INTO worktrees (id,task_id,repo_root,path,branch,base_branch,base_commit,status,ephemeral,created_at,updated_at)
            VALUES ('worktree','{TASK}','{}','{}','run','main','{base}','integrated',1,'now','now');
        "#, repo.display(), checkout.display())).await.unwrap();
        Self {
            _directory: directory,
            checkout,
            database,
            base,
        }
    }
}
#[tokio::test]
async fn reopening_core_rows_obeys_compiled_edition() {
    let fixture = Fixture::new().await;
    for state in ["active", "integrated"] {
        fixture
            .database
            .execute_unprepared(&format!("UPDATE worktrees SET status='{state}'"))
            .await
            .unwrap();
        let service = WorktreeStatusService::new(fixture.database.clone());
        let view = service.status(TASK).await.unwrap();
        if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
            assert_eq!(view.kind, "worktree");
            assert!(view.ephemeral);
        } else {
            assert_ne!(
                view.kind, "worktree",
                "Pocock must ignore retained Core rows"
            );
            assert!(!view.ephemeral);
        }
        assert!(fixture.checkout.is_dir());
    }
}

#[tokio::test]
async fn confirmed_discard_preserves_core_child_and_manual_ancestor_in_pocock() {
    use ticketry_workspace_runtime::{
        install_workspace_operations, RepositoryLocks, WorkspaceOperationJournal,
        WorktreeDiscardService,
    };
    let fixture = Fixture::new().await;
    let repo = fixture._directory.path().join("repo");
    let parent = fixture._directory.path().join("manual");
    git(
        &repo,
        &["worktree", "add", "-b", "manual", parent.to_str().unwrap()],
    );
    let parent_id = "60000000000000000000000000000002";
    fixture.database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_issue (id,project_id,type,issue_type_id,state_revision,name,sequence_id,is_archived,rank,description,workspace_tab_order,created_at,updated_at)
        VALUES ('{parent_id}','project','task','type',1,'Parent',2824,0,'b','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
        UPDATE worktracker_issue SET parent_id='{parent_id}' WHERE id='{TASK}';
        INSERT INTO worktrees (id,task_id,repo_root,path,branch,base_branch,base_commit,status,ephemeral,created_at,updated_at)
        VALUES ('manual','{parent_id}','{}','{}','manual','main','{}','active',0,'now','now');
        UPDATE worktrees SET status='active' WHERE id='worktree';
    "#, repo.display(), parent.display(), fixture.base)).await.unwrap();
    install_workspace_operations(&fixture.database)
        .await
        .unwrap();
    let discard = WorktreeDiscardService::new(
        fixture.database.clone(),
        WorkspaceOperationJournal::new(fixture.database.clone()),
        None,
        RepositoryLocks::shared(),
    );
    let result = discard
        .discard(TASK, &uuid::Uuid::new_v4().to_string())
        .await;
    if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        assert!(result.unwrap().removed);
        assert!(!fixture.checkout.exists());
    } else {
        assert!(
            result.is_err(),
            "Pocock must refuse a confirmed discard targeting a Core checkout"
        );
        assert!(fixture.checkout.is_dir());
    }
    assert!(
        parent.is_dir(),
        "A Core child must never redirect discard to its manual ancestor"
    );
    assert!(!git(&repo, &["branch", "--list", "manual"]).is_empty());
}

#[tokio::test]
async fn abandoned_core_discard_is_deferred_in_pocock_and_resumes_in_core() {
    use sha2::{Digest, Sha256};
    use ticketry_workspace_runtime::{
        install_workspace_operations, RepositoryLocks, WorkspaceOperationIntent,
        WorkspaceOperationJournal, WorkspaceOperationKind, WorktreeDiscardService,
    };
    let fixture = Fixture::new().await;
    let repo = fixture
        ._directory
        .path()
        .join("repo")
        .canonicalize()
        .unwrap();
    install_workspace_operations(&fixture.database)
        .await
        .unwrap();
    let journal = WorkspaceOperationJournal::new(fixture.database.clone());
    let operation_id = uuid::Uuid::new_v4().to_string();
    journal.prepare(WorkspaceOperationIntent {
        operation_id: operation_id.clone(), kind: WorkspaceOperationKind::WorktreeDiscard,
        intent_version: 1, resource_key: format!("worktree/{TASK}"),
        payload: serde_json::json!({"worktreeId":"worktree","taskId":TASK,"branch":"run","checkoutName":"run","repositoryDigest":format!("{:x}", Sha256::digest(repo.to_string_lossy().as_bytes()))}),
    }).await.unwrap();
    let before = journal.find(&operation_id).await.unwrap().unwrap();
    let discard = WorktreeDiscardService::new(
        fixture.database.clone(),
        journal.clone(),
        None,
        RepositoryLocks::shared(),
    );
    discard.reconciler().reconcile().await.unwrap();
    let after = journal.find(&operation_id).await.unwrap().unwrap();
    if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        assert_eq!(after.state, "applied");
        assert!(!fixture.checkout.exists());
    } else {
        assert_eq!(
            after.state, before.state,
            "Pocock must leave Core recovery available"
        );
        assert!(fixture.checkout.is_dir());
        assert_eq!(discard.sweep_integrated().await.unwrap(), 0);
        assert!(fixture.checkout.is_dir());
    }
}

#[tokio::test]
async fn ordinary_manual_worktree_can_still_be_discarded_in_both_editions() {
    use ticketry_workspace_runtime::{
        install_workspace_operations, RepositoryLocks, WorkspaceOperationJournal,
        WorktreeDiscardService,
    };
    let fixture = Fixture::new().await;
    fixture
        .database
        .execute_unprepared("UPDATE worktrees SET ephemeral=0,status='active'")
        .await
        .unwrap();
    install_workspace_operations(&fixture.database)
        .await
        .unwrap();
    let discard = WorktreeDiscardService::new(
        fixture.database.clone(),
        WorkspaceOperationJournal::new(fixture.database.clone()),
        None,
        RepositoryLocks::shared(),
    );
    let result = discard
        .discard(TASK, &uuid::Uuid::new_v4().to_string())
        .await
        .unwrap();
    assert!(result.removed);
    assert!(!fixture.checkout.exists());
}

#[tokio::test]
async fn module_listing_ignores_retained_core_rows_and_keeps_manual_worktrees() {
    use ticketry_entities::project;
    use ticketry_workspace_runtime::WorktreeChangesService;
    let fixture = Fixture::new().await;
    let module = "60000000000000000000000000000003";
    let manual = "60000000000000000000000000000004";
    let repo = fixture._directory.path().join("repo");
    let checkout = fixture._directory.path().join("manual");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "manual",
            checkout.to_str().unwrap(),
        ],
    );
    let backend = fixture.database.get_database_backend();
    fixture
        .database
        .execute_raw(backend.build(&Schema::new(backend).create_table_from_entity(project::Entity)))
        .await
        .unwrap();
    fixture.database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_project (id,name,slug,description,seq_counter,state_revision,created_at,updated_at,onboarding_required)
        VALUES ('project','Project','CODIN','',3000,1,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0);
        INSERT INTO worktracker_issue (id,project_id,type,issue_type_id,state_revision,name,sequence_id,is_archived,rank,description,workspace_tab_order,created_at,updated_at)
        VALUES ('{module}','project','module','type',1,'Module',2800,0,'a','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP),
        ('{manual}','project','task','type',1,'Manual',2801,0,'b','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
        UPDATE worktracker_issue SET module_id='{module}',parent_id='{module}' WHERE id IN ('{TASK}','{manual}');
        UPDATE worktrees SET module_id='{module}',status='active';
        INSERT INTO worktrees (id,task_id,module_id,repo_root,path,branch,base_branch,base_commit,status,ephemeral,created_at,updated_at)
        VALUES ('manual','{manual}','{module}','{}','{}','manual','main','{}','active',0,'now','now');
    "#, repo.display(), checkout.display(), fixture.base)).await.unwrap();
    let service =
        WorktreeChangesService::from_status(WorktreeStatusService::new(fixture.database.clone()));
    let listing = service.module_version_control(module, true).await.unwrap();
    let tasks = listing
        .worktrees
        .iter()
        .filter(|row| row.kind == "task")
        .collect::<Vec<_>>();
    assert!(tasks
        .iter()
        .any(|row| row.branch.as_deref() == Some("manual")));
    if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().any(|row| row.branch.as_deref() == Some("run")));
    } else {
        assert_eq!(tasks.len(), 1);
    }
    assert!(!listing.worktrees_truncated);
}
