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
    service: WorktreeStatusService,
    base: String,
}
impl Fixture {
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
            service: WorktreeStatusService::new(database.clone()),
            database,
            base,
        }
    }
}
#[tokio::test]
async fn dirty_integrated_run_checkout_reports_work_after_integration() {
    let fixture = Fixture::new().await;
    std::fs::write(fixture.checkout.join("owner-work.md"), "new work\n").unwrap();
    let status = fixture.service.status(TASK).await.unwrap();
    assert_eq!(status.state.as_deref(), Some("integrated"));
    assert_eq!(status.reason.as_deref(), Some("Work after integration"));
    assert_eq!(status.dirty, Some(true));
}

#[tokio::test]
async fn commits_after_the_recorded_integrated_tip_report_work_after_integration() {
    let fixture = Fixture::new().await;
    fixture.record_merge().await;
    assert_eq!(fixture.service.status(TASK).await.unwrap().reason, None);
    std::fs::write(fixture.checkout.join("owner-work.md"), "new commit\n").unwrap();
    git(&fixture.checkout, &["add", "."]);
    git(
        &fixture.checkout,
        &["commit", "-m", "post-integration work"],
    );
    let status = fixture.service.status(TASK).await.unwrap();
    assert_eq!(status.clean, Some(true));
    assert_eq!(status.reason.as_deref(), Some("Work after integration"));
}
