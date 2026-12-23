use sea_orm::{ConnectionTrait, Database, EntityTrait, Schema, Set};
use std::{path::Path, process::Command};
use ticketry_entities::worktree;
use ticketry_workspace_runtime::{
    install_workspace_operations, RunWorktreeIntegrationService, WorktreeStatusService,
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
    service: RunWorktreeIntegrationService,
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
            service: RunWorktreeIntegrationService::new(WorktreeStatusService::new(
                database.clone(),
            )),
        }
    }
}

#[tokio::test]
async fn integrates_unchecked_out_base_with_compare_and_swap() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    git(&fixture.repo, &["checkout", "--detach"]);
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    let result = fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000001", &verified)
        .await
        .unwrap();
    assert_eq!(
        git(&fixture.repo, &["rev-parse", "main"]),
        git(&fixture.child, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        result.integrated_range,
        format!("{}..{}", fixture.base, verified.child_tip)
    );
}

#[tokio::test]
async fn verification_retains_exact_dirty_output_and_keeps_base_unchanged() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.child.join("uncommitted"), "dirty").unwrap();
    let error = fixture
        .service
        .verify("run", &fixture.base)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_dirty");
    assert!(error.to_string().contains("?? uncommitted\n"));
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
}

#[tokio::test]
async fn checked_out_base_is_fast_forwarded_through_the_operation_journal() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000002", &verified)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(fixture.repo.join("change")).unwrap(),
        "child"
    );
    assert_eq!(git(&fixture.repo, &["status", "--porcelain"]), "");
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn verification_reports_wrong_branch_operation_and_missing_rebase() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    git(&fixture.child, &["checkout", "-b", "wrong"]);
    let error = fixture
        .service
        .verify("run", &fixture.base)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_wrong_branch");
    assert!(error.to_string().contains("wrong\n"));
    git(&fixture.child, &["checkout", "child"]);
    let state_path = git(&fixture.child, &["rev-parse", "--git-path", "MERGE_HEAD"]);
    let state_path = std::path::PathBuf::from(state_path);
    let state_path = if state_path.is_absolute() {
        state_path
    } else {
        fixture.child.join(state_path)
    };
    std::fs::write(&state_path, format!("{}\n", fixture.base)).unwrap();
    let error = fixture
        .service
        .verify("run", &fixture.base)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_operation_in_progress");
    assert!(error.to_string().contains("MERGE_HEAD\n"));
    std::fs::remove_file(state_path).unwrap();
    std::fs::write(fixture.repo.join("advanced"), "new base").unwrap();
    git(&fixture.repo, &["add", "."]);
    git(&fixture.repo, &["commit", "-m", "advance base"]);
    let base = git(&fixture.repo, &["rev-parse", "HEAD"]);
    let error = fixture.service.verify("run", &base).await.unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_not_rebased");
}

#[tokio::test]
async fn integration_rechecks_base_after_checks_and_accepts_rebased_retry() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    std::fs::write(fixture.repo.join("advanced"), "new base").unwrap();
    git(&fixture.repo, &["add", "."]);
    git(&fixture.repo, &["commit", "-m", "other module wins"]);
    let winning_tip = git(&fixture.repo, &["rev-parse", "HEAD"]);
    let error = fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000003", &verified)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_base_advanced");
    assert!(error
        .to_string()
        .contains("the base advanced during your turn"));
    assert_eq!(git(&fixture.repo, &["rev-parse", "HEAD"]), winning_tip);
    git(&fixture.child, &["rebase", "main"]);
    let retried = fixture.service.verify("run", &winning_tip).await.unwrap();
    fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000004", &retried)
        .await
        .unwrap();
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "3");
}

#[tokio::test]
async fn replay_keeps_integrated_record_and_preserves_checkout_and_branch() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    let operation = "00000000-0000-0000-0000-000000000005";
    let first = fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap();
    let replay = fixture
        .service
        .integrate(operation, &verified)
        .await
        .unwrap();
    assert_eq!(first, replay);
    assert!(fixture.child.is_dir());
    assert_eq!(
        git(&fixture.repo, &["rev-parse", "child"]),
        verified.child_tip
    );
}

#[tokio::test]
async fn two_modules_sharing_a_base_reject_the_slower_verified_tip_then_retry() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let sibling = fixture._directory.path().join("sibling");
    git(
        &fixture.repo,
        &[
            "worktree",
            "add",
            "-b",
            "sibling",
            sibling.to_str().unwrap(),
            &fixture.base,
        ],
    );
    std::fs::write(sibling.join("other-module"), "independent").unwrap();
    git(&sibling, &["add", "."]);
    git(&sibling, &["commit", "-m", "other module"]);
    // Each module owns its row and turn; only the repository effect is shared.
    let database = fixture.database.clone();
    let mut row = worktree::Entity::find_by_id("run")
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    row.id = "other-run".into();
    row.task_id = "other-task".into();
    row.module_id = Some("other-module".into());
    row.path = sibling.to_str().unwrap().into();
    row.branch = "sibling".into();
    worktree::Entity::insert(worktree::ActiveModel::from(row))
        .exec(&database)
        .await
        .unwrap();
    let first = fixture.service.verify("run", &fixture.base).await.unwrap();
    let slower = fixture
        .service
        .verify("other-run", &fixture.base)
        .await
        .unwrap();
    fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000006", &first)
        .await
        .unwrap();
    let error = fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000007", &slower)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_base_advanced");
    git(&sibling, &["rebase", "main"]);
    let next_base = fixture.service.base_tip("other-run").await.unwrap();
    let retry = fixture
        .service
        .verify("other-run", &next_base)
        .await
        .unwrap();
    fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000008", &retry)
        .await
        .unwrap();
    assert_eq!(git(&fixture.repo, &["rev-list", "--count", "main"]), "3");
    assert!(fixture.repo.join("change").exists());
    assert!(fixture.repo.join("other-module").exists());
}

#[tokio::test]
async fn checks_cannot_leave_changes_and_dirty_base_is_not_advanced() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    let verified = fixture.service.verify("run", &fixture.base).await.unwrap();
    std::fs::write(fixture.child.join("check-output"), "dirty").unwrap();
    let error = fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000009", &verified)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_dirty");
    assert!(error.to_string().contains("?? check-output\n"));
    std::fs::remove_file(fixture.child.join("check-output")).unwrap();
    std::fs::write(fixture.repo.join("base"), "local edit").unwrap();
    let error = fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000010", &verified)
        .await
        .unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_base_dirty");
    assert!(error.to_string().contains(" M base\n"));
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
}

#[tokio::test]
async fn resolved_rebase_with_retained_rebase_head_is_ready_to_integrate() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.child.join("base"), "child change\n").unwrap();
    git(&fixture.child, &["add", "base"]);
    git(
        &fixture.child,
        &["commit", "-m", "conflicting child change"],
    );
    std::fs::write(fixture.repo.join("base"), "base change\n").unwrap();
    git(&fixture.repo, &["add", "base"]);
    git(&fixture.repo, &["commit", "-m", "conflicting base change"]);
    let base = git(&fixture.repo, &["rev-parse", "main"]);
    let conflict = Command::new("git")
        .arg("-C")
        .arg(&fixture.child)
        .args(["rebase", "main"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    std::fs::write(fixture.child.join("base"), "base change\nchild change\n").unwrap();
    git(&fixture.child, &["add", "base"]);
    git(
        &fixture.child,
        &["-c", "core.editor=true", "rebase", "--continue"],
    );
    assert_eq!(git(&fixture.child, &["status", "--porcelain"]), "");
    // Git retains this diagnostic pseudo-ref after removing active rebase state.
    assert!(!git(&fixture.child, &["rev-parse", "REBASE_HEAD"]).is_empty());
    let verified = fixture.service.verify("run", &base).await.unwrap();
    fixture
        .service
        .integrate("00000000-0000-0000-0000-000000000011", &verified)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(fixture.repo.join("base")).unwrap(),
        "base change\nchild change\n"
    );
}

#[tokio::test]
async fn dirty_base_blocks_before_agent_turn_and_recovers_when_clean() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.repo.join("base"), "owner edit").unwrap();
    let error = fixture.service.base_tip("run").await.unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_base_dirty");
    assert!(error.to_string().contains(" M base"));
    git(&fixture.repo, &["restore", "base"]);
    assert_eq!(fixture.service.base_tip("run").await.unwrap(), fixture.base);
}

#[path = "run_worktree_integration/base.rs"]
mod base;
#[path = "run_worktree_integration/recovery.rs"]
mod recovery;
#[path = "run_worktree_integration/pocock_refusal.rs"]
mod pocock_refusal;
