use sea_orm::{ConnectionTrait, Database, EntityTrait, Schema, Set};
use std::{path::Path, process::Command};
use ticketry_entities::{
    agent_run, session, stage_pipeline_run, stage_pipeline_step_attempt, worktree,
};
use ticketry_workspace_runtime::{
    install_workspace_operations, RepositoryLocks, WorkspaceOperationIntent,
    WorkspaceOperationJournal, WorkspaceOperationKind, WorktreeDiscardService,
};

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
    repo: std::path::PathBuf,
    child: std::path::PathBuf,
    base: String,
    database: sea_orm::DatabaseConnection,
}
impl Fixture {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let repo = directory.path().join("repo");
        let child = directory.path().join("child");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        git(&repo, &["config", "user.email", "fixture@ticketry.invalid"]);
        std::fs::write(repo.join("base"), "base").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-m", "base"]);
        let base = git(&repo, &["rev-parse", "HEAD"]);
        git(
            &repo,
            &["worktree", "add", "-b", "child", child.to_str().unwrap()],
        );
        std::fs::write(child.join("change"), "child").unwrap();
        git(&child, &["add", "."]);
        git(&child, &["commit", "-m", "child"]);
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared("PRAGMA foreign_keys=OFF")
            .await
            .unwrap();
        let builder = database.get_database_backend();
        database
            .execute_raw(
                builder.build(&Schema::new(builder).create_table_from_entity(worktree::Entity)),
            )
            .await
            .unwrap();
        for table in [
            Schema::new(builder).create_table_from_entity(agent_run::Entity),
            Schema::new(builder).create_table_from_entity(session::Entity),
            Schema::new(builder).create_table_from_entity(stage_pipeline_run::Entity),
            Schema::new(builder).create_table_from_entity(stage_pipeline_step_attempt::Entity),
        ] {
            database.execute_raw(builder.build(&table)).await.unwrap();
        }
        install_workspace_operations(&database).await.unwrap();
        worktree::Entity::insert(worktree::ActiveModel {
            id: Set("run".into()),
            task_id: Set("task".into()),
            module_id: Set(Some("first-module".into())),
            repo_root: Set(repo.to_str().unwrap().into()),
            path: Set(child.to_str().unwrap().into()),
            branch: Set("child".into()),
            base_branch: Set("main".into()),
            base_commit: Set(base.clone()),
            status: Set("active".into()),
            ephemeral: Set(true),
            created_at: Set("2026-10-12T00:00:00Z".into()),
            updated_at: Set("2026-10-12T00:00:00Z".into()),
            ..Default::default()
        })
        .exec(&database)
        .await
        .unwrap();
        Self {
            _directory: directory,
            repo,
            child,
            base,
            database: database.clone(),
        }
    }
}

impl Fixture {
    fn discard(&self) -> WorktreeDiscardService {
        WorktreeDiscardService::new(
            self.database.clone(),
            WorkspaceOperationJournal::new(self.database.clone()),
            None,
            RepositoryLocks::shared(),
        )
    }
    async fn integrated(&self) {
        let tip = git(&self.child, &["rev-parse", "HEAD"]);
        git(&self.repo, &["merge", "--ff-only", "child"]);
        self.database
            .execute_unprepared("UPDATE worktrees SET status='integrated'")
            .await
            .unwrap();
        self.database.execute_unprepared(&format!("INSERT INTO stage_pipeline_runs (id,decision_id,issue_id,issue_type_id,state_id,workflow_revision,worktree_id,checkout_path,launch_configuration,pipeline_snapshot,status,current_step_index,created_at,updated_at) VALUES ('pipeline','decision','task','type','state',1,'run','path','{{}}','[]','passed',0,'now','now'); INSERT INTO stage_pipeline_step_attempts (id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at,merge_phase,integrated_range) VALUES ('attempt','pipeline','merge',0,1,'merge','merge','passed','now','now','integrated','{}..{}')", self.base, tip)).await.unwrap();
    }
}
#[tokio::test]
async fn removes_integrated_run_checkout_branch_and_record() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 1);
    assert!(!fixture.child.exists());
    assert_eq!(git(&fixture.repo, &["branch", "--list", "child"]), "");
    assert!(worktree::Entity::find_by_id("run")
        .one(&fixture.database)
        .await
        .unwrap()
        .is_none());
    assert!(fixture.repo.join("change").exists());
}

#[tokio::test]
async fn keeps_work_after_integration() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    std::fs::write(fixture.child.join("uncommitted"), "owner work").unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    assert!(fixture.child.join("uncommitted").exists());
    git(&fixture.child, &["add", "."]);
    git(&fixture.child, &["commit", "-m", "after integration"]);
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    assert!(fixture.child.exists());
}

#[tokio::test]
async fn live_run_and_terminal_defer_cleanup_until_they_end() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    let cwd = fixture.child.join("subdirectory");
    std::fs::create_dir(&cwd).unwrap();
    fixture.database.execute_unprepared(&format!("INSERT INTO agent_runs (id,issue_id,status,started_at,cwd,scope,launch_unattended) VALUES ('agent','task','running','now','{}','task',0)", cwd.display())).await.unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    fixture.database.execute_unprepared("UPDATE agent_runs SET ended_at='now',status='ended'; INSERT INTO agent_terminal_sessions (agent_run_id,tmux_session_name,task_id,module_id,project_id,created_at,scope,runtime_cleanup_pending,output_sequence) VALUES ('agent','tmux','task','first-module','project','now','task',0,0)").await.unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    fixture
        .database
        .execute_unprepared(
            "UPDATE agent_terminal_sessions SET terminated_at='now',runtime_cleanup_pending=1",
        )
        .await
        .unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    fixture
        .database
        .execute_unprepared("UPDATE agent_terminal_sessions SET runtime_cleanup_pending=0")
        .await
        .unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 1);
}

#[tokio::test]
async fn manual_worktrees_and_unknown_integration_evidence_are_retained() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    fixture.database.execute_unprepared("UPDATE worktrees SET ephemeral=0,pull_request_url='https://github.com/fixture/project/pull/1'").await.unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    fixture
        .database
        .execute_unprepared(
            "UPDATE worktrees SET ephemeral=1; UPDATE stage_pipeline_step_attempts SET integrated_range='unknown'",
        )
        .await
        .unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    fixture
        .database
        .execute_unprepared("DELETE FROM stage_pipeline_step_attempts")
        .await
        .unwrap();
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    assert!(fixture.child.exists());
}

impl Fixture {
    async fn prepare_automatic_removal(&self) -> String {
        use sha2::{Digest, Sha256};
        let operation = uuid::Uuid::new_v4().to_string();
        let tip = git(&self.repo, &["rev-parse", "main"]);
        WorkspaceOperationJournal::new(self.database.clone()).prepare(WorkspaceOperationIntent {
            operation_id: operation.clone(), kind: WorkspaceOperationKind::WorktreeDiscard,
            intent_version: 2, resource_key: "worktree/task".into(),
            payload: serde_json::json!({"worktreeId":"run","taskId":"task","branch":"child","checkoutName":"child","repositoryDigest":format!("{:x}",Sha256::digest(self.repo.canonicalize().unwrap().to_string_lossy().as_bytes())),"integratedTip":tip}),
        }).await.unwrap();
        operation
    }
}

#[tokio::test]
async fn partial_removal_converges_through_the_journal_on_restart() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    for branch_removed in [false, true] {
        let fixture = Fixture::new().await;
        fixture.integrated().await;
        let operation = fixture.prepare_automatic_removal().await;
        git(
            &fixture.repo,
            &["worktree", "remove", fixture.child.to_str().unwrap()],
        );
        if branch_removed {
            git(&fixture.repo, &["branch", "-D", "child"]);
        }
        fixture.discard().reconciler().reconcile().await.unwrap();
        assert!(!fixture.child.exists());
        assert_eq!(git(&fixture.repo, &["branch", "--list", "child"]), "");
        assert!(worktree::Entity::find_by_id("run")
            .one(&fixture.database)
            .await
            .unwrap()
            .is_none());
        let record = WorkspaceOperationJournal::new(fixture.database.clone())
            .find(&operation)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(record.state, "applied");
        fixture.discard().reconciler().reconcile().await.unwrap();
    }
}

#[tokio::test]
async fn journal_recovery_preserves_new_work_after_preparation() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    fixture.prepare_automatic_removal().await;
    std::fs::write(fixture.child.join("late-work"), "owner work").unwrap();
    fixture.discard().reconciler().reconcile().await.unwrap();
    assert!(fixture.child.join("late-work").exists());
    assert!(worktree::Entity::find_by_id("run")
        .one(&fixture.database)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn cleanup_keeps_remote_branch() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    let remote = fixture._directory.path().join("remote.git");
    std::fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "--bare"]);
    git(
        &fixture.repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&fixture.repo, &["push", "origin", "child"]);
    let remote_tip = git(&remote, &["rev-parse", "refs/heads/child"]);
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 1);
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/child"]), remote_tip);
}

#[tokio::test]
async fn recovery_preserves_a_branch_advanced_after_checkout_removal() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    fixture.prepare_automatic_removal().await;
    git(
        &fixture.repo,
        &["worktree", "remove", fixture.child.to_str().unwrap()],
    );
    std::fs::write(fixture.repo.join("later-commit"), "later").unwrap();
    git(&fixture.repo, &["add", "."]);
    git(&fixture.repo, &["commit", "-m", "later commit"]);
    let tip = git(&fixture.repo, &["rev-parse", "HEAD"]);
    git(&fixture.repo, &["update-ref", "refs/heads/child", &tip]);
    fixture.discard().reconciler().reconcile().await.unwrap();
    assert_eq!(git(&fixture.repo, &["rev-parse", "child"]), tip);
    assert!(worktree::Entity::find_by_id("run")
        .one(&fixture.database)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn automatic_cleanup_preserves_pipeline_lifecycle_and_merge_history() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    for lifecycle in ["running", "held"] {
        let fixture = Fixture::new().await;
        fixture.integrated().await;
        let backend = fixture.database.get_database_backend();
        fixture
            .database
            .execute_raw(backend.build(
                &Schema::new(backend).create_table_from_entity(ticketry_entities::issue::Entity),
            ))
            .await
            .unwrap();
        fixture
            .database
            .execute_unprepared(&format!(
                "UPDATE stage_pipeline_runs SET status='{lifecycle}'"
            ))
            .await
            .unwrap();
        let before = stage_pipeline_run::Entity::find_by_id("pipeline")
            .one(&fixture.database)
            .await
            .unwrap()
            .unwrap();
        let history = stage_pipeline_step_attempt::Entity::find_by_id("attempt")
            .one(&fixture.database)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 1);
        assert_eq!(
            stage_pipeline_run::Entity::find_by_id("pipeline")
                .one(&fixture.database)
                .await
                .unwrap()
                .unwrap(),
            before
        );
        assert_eq!(
            stage_pipeline_step_attempt::Entity::find_by_id("attempt")
                .one(&fixture.database)
                .await
                .unwrap()
                .unwrap(),
            history
        );
    }
}

#[tokio::test]
async fn retains_an_integrated_checkout_when_the_base_no_longer_contains_its_tip() {
    let fixture = Fixture::new().await;
    fixture.integrated().await;
    git(&fixture.repo, &["checkout", "--detach"]);
    git(
        &fixture.repo,
        &["update-ref", "refs/heads/main", &fixture.base],
    );
    assert_eq!(fixture.discard().sweep_integrated().await.unwrap(), 0);
    assert!(fixture.child.exists());
    assert!(!git(&fixture.repo, &["branch", "--list", "child"]).is_empty());
}

#[path = "integrated_run_cleanup/isolation.rs"]
mod isolation;
