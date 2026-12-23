//! Post-integration status through the public read service over real Git.
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, Schema};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use ticketry_entities::{
    issue, project, stage_pipeline_run, stage_pipeline_step_attempt, worktree,
};
use ticketry_workspace_runtime::{WorktreeChangesService, WorktreeStatusService};

const TASK: &str = "60000000000000000000000000000001";
const MODULE: &str = "60000000000000000000000000000003";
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
    async fn module_listing(&self) -> ticketry_workspace_runtime::ModuleVersionControlView {
        let backend = self.database.get_database_backend();
        self.database
            .execute_raw(
                backend.build(&Schema::new(backend).create_table_from_entity(project::Entity)),
            )
            .await
            .unwrap();
        self.database.execute_unprepared(&format!(r#"
            INSERT INTO worktracker_project (id,name,slug,description,seq_counter,state_revision,created_at,updated_at,onboarding_required)
            VALUES ('project','Project','CODIN','',3000,1,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0);
            INSERT INTO worktracker_issue (id,project_id,type,issue_type_id,state_revision,name,sequence_id,is_archived,rank,description,workspace_tab_order,created_at,updated_at)
            VALUES ('{MODULE}','project','module','type',1,'Module',2800,0,'a','','[]',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
            UPDATE worktracker_issue SET module_id='{MODULE}',parent_id='{MODULE}' WHERE id='{TASK}';
            UPDATE worktrees SET module_id='{MODULE}';
        "#)).await.unwrap();
        WorktreeChangesService::from_status(self.service.clone())
            .module_version_control(MODULE, true)
            .await
            .unwrap()
    }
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
async fn module_listing_reports_retained_dirty_integrated_checkout() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.checkout.join("owner-work.md"), "new work\n").unwrap();
    let listing = fixture.module_listing().await;
    let row = listing
        .worktrees
        .iter()
        .find(|row| row.kind == "task")
        .expect("retained integrated checkout must remain in module status");
    assert!(row.available);
    assert_eq!(row.dirty, Some(true));
    assert_eq!(row.reason.as_deref(), Some("Work after integration"));
}

#[tokio::test]
async fn integrated_checkout_without_merge_evidence_reports_uncertainty() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let fixture = Fixture::new().await;
    let status = fixture.service.status(TASK).await.unwrap();
    assert_eq!(status.clean, Some(true));
    assert_eq!(
        status.reason.as_deref(),
        Some("Integration evidence unavailable")
    );
    let listing = fixture.module_listing().await;
    let row = listing
        .worktrees
        .iter()
        .find(|row| row.kind == "task")
        .unwrap();
    assert_eq!(
        row.reason.as_deref(),
        Some("Integration evidence unavailable")
    );
}
#[tokio::test]
async fn dirty_integrated_run_checkout_reports_work_after_integration() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.checkout.join("owner-work.md"), "new work\n").unwrap();
    let status = fixture.service.status(TASK).await.unwrap();
    assert_eq!(status.state.as_deref(), Some("integrated"));
    assert_eq!(status.reason.as_deref(), Some("Work after integration"));
    assert_eq!(status.dirty, Some(true));
}

#[tokio::test]
async fn commits_after_the_recorded_integrated_tip_report_work_after_integration() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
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
    let listing = fixture.module_listing().await;
    let row = listing
        .worktrees
        .iter()
        .find(|row| row.kind == "task")
        .unwrap();
    assert!(row.available);
    assert_eq!(row.dirty, Some(false));
    assert_eq!(row.reason.as_deref(), Some("Work after integration"));
}

#[tokio::test]
async fn reopening_core_rows_obeys_the_compiled_edition() {
    let fixture = Fixture::new().await;
    for state in ["active", "conflict", "integrated"] {
        fixture
            .database
            .execute_unprepared(&format!("UPDATE worktrees SET status='{state}'"))
            .await
            .unwrap();
        let status = WorktreeStatusService::new(fixture.database.clone())
            .status(TASK)
            .await
            .unwrap();
        if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
            assert_eq!(status.state.as_deref(), Some(state));
        } else {
            assert_ne!(status.kind, "worktree");
            assert_eq!(status.path, None);
        }
    }
}

#[tokio::test]
async fn generated_worktree_reads_scope_core_rows_before_pagination() {
    let fixture = Fixture::new().await;
    fixture.database.execute_unprepared("UPDATE worktrees SET ticket_seq=1; INSERT INTO worktrees (id,task_id,repo_root,path,branch,base_branch,base_commit,status,ephemeral,ticket_seq,created_at,updated_at) SELECT 'manual','manual-task',repo_root,path,'manual',base_branch,base_commit,'active',0,2,created_at,updated_at FROM worktrees").await.unwrap();
    let schema =
        ticketry_graphql_schema::generated_contract_schema(fixture.database.clone()).unwrap();
    let response = schema.execute("{ worktrees(orderBy:{ticketSeq:ASC},pagination:{offset:{offset:0,limit:1}}) { nodes { id } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let value = serde_json::to_value(response.data).unwrap();
    let expected =
        if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
            "worktree"
        } else {
            "manual"
        };
    assert_eq!(value["worktrees"]["nodes"][0]["id"], expected);
}
