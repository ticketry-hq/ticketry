//! Real-Git acceptance of claim-time placement through the campaign service.
use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use ticketry_launch::{LaunchPathsRequest, LaunchPathsService, LaunchScope};
use ticketry_provider::{
    provider_contract, DirectoryTrustContext, DirectoryTrustInspection, DirectoryTrustPreparation,
    Provider,
};
use ticketry_workspace_runtime::WorktreeStatusService;

#[test]
fn parallel_children_have_isolated_committed_checkouts_and_reset_preserves_them() {
    if !has(EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let state = tempfile::tempdir().unwrap();
    assert!(Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "run_worktrees::parallel_children_git_acceptance",
            "--ignored",
            "--nocapture"
        ])
        .env("TICKETRY_RUN_WORKTREE_TEST", "1")
        .env("CODEX_HOME", state.path().join("codex"))
        .env("MUXED_WORKTREES_DIR", state.path().join("checkouts"))
        .status()
        .unwrap()
        .success());
}

#[derive(Default)]
struct PlacementRuntime {
    inner: Runtime,
    database: Option<DatabaseConnection>,
    directories: Mutex<std::collections::HashMap<String, String>>,
}

#[async_trait]
impl TerminalLaunchRuntime for PlacementRuntime {
    async fn observe(&self, run: &str) -> TerminalRuntimeObservation {
        self.inner.observe(run).await
    }
    async fn materialize_and_create(
        &self,
        material: &launch_material::Model,
        checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        let paths = LaunchPathsService::new(self.database.as_ref().unwrap().clone())
            .resolve(LaunchPathsRequest {
                version: 1,
                scope: LaunchScope::Task,
                agent_run_id: material.agent_run_id.clone(),
                project_id: PROJECT_ID.to_owned(),
                module_id: Some(MODULE_ID.to_owned()),
                task_id: Some(material.task_id.clone()),
                document_id: None,
            })
            .await
            .unwrap();
        self.directories
            .lock()
            .unwrap()
            .insert(material.task_id.clone(), paths.working_directory.unwrap());
        self.inner
            .materialize_and_create(material, checkpoint)
            .await
    }
}

#[tokio::test]
#[ignore = "disposable provider configuration is supplied by subprocess wrapper"]
async fn parallel_children_git_acceptance() {
    if std::env::var_os("TICKETRY_RUN_WORKTREE_TEST").is_none() {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let repository = harness.data_directory().join("repository");
    std::fs::create_dir(&repository).unwrap();
    git(&repository, &["init", "-b", "main"]);
    git(
        &repository,
        &["config", "user.email", "fixture@example.test"],
    );
    git(&repository, &["config", "user.name", "Fixture"]);
    std::fs::write(repository.join("tracked.txt"), "committed\n").unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Fixture base"]);
    let base_commit = git(&repository, &["rev-parse", "HEAD"]);
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(&compact(MODULE_ID), repository.to_str().unwrap())
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{BLOCKED}','{READY}')"
        ))
        .await
        .unwrap();
    trust(&repository);
    let runtime = Arc::new(PlacementRuntime {
        database: Some(database.clone()),
        ..Default::default()
    });
    let service =
        service_with_terminal(&database, launch_service(database.clone(), runtime.clone()));
    let first = service
        .create_or_press(request(Some(ExecutionMode::Parallel)))
        .await
        .unwrap();
    assert_eq!(task_ids(&first), [CHILD_A, CHILD_B]);
    let status = WorktreeStatusService::new(database.clone());
    for (child, sequence, slug) in [(CHILD_A, 9001, "child-a"), (CHILD_B, 9002, "child-b")] {
        let view = status.status(child).await.unwrap();
        assert_eq!(
            view.kind, "worktree",
            "parallel child must own a run checkout"
        );
        assert!(!view.is_shared);
        assert!(view.ephemeral);
        assert_eq!(view.base_branch.as_deref(), Some("main"));
        assert_eq!(view.base_commit.as_deref(), Some(base_commit.as_str()));
        assert_eq!(
            view.branch.as_deref(),
            Some(format!("wt/CODIN-{sequence}-{slug}").as_str())
        );
        let expected = PathBuf::from(std::env::var_os("MUXED_WORKTREES_DIR").unwrap())
            .join("repository")
            .join(format!("CODIN-{sequence}-{slug}"));
        assert_eq!(Path::new(view.path.as_ref().unwrap()), expected);
        assert_eq!(git(&expected, &["rev-parse", "HEAD"]), base_commit);
        assert_eq!(
            runtime.directories.lock().unwrap()[child],
            expected.to_str().unwrap()
        );
        assert!(matches!(
            provider_contract(Provider::Codex).inspect_directory_trust(DirectoryTrustContext {
                directory: &expected,
                trust_file: None,
                executable: None
            }),
            DirectoryTrustInspection::Trusted
        ));
    }
    let worktrees_before = git(&repository, &["worktree", "list", "--porcelain"]);
    let replay = service_with_terminal(&database, launch_service(database.clone(), runtime));
    assert!(replay.advance(TASK_ID).await.unwrap().launched.is_empty());
    assert_eq!(
        git(&repository, &["worktree", "list", "--porcelain"]),
        worktrees_before
    );
    replay
        .reset(TASK_ID, &GraphAccess::caller_roots(PROJECT_ID, [TASK_ID]))
        .await
        .unwrap();
    assert_eq!(
        git(&repository, &["worktree", "list", "--porcelain"]),
        worktrees_before
    );
    assert!(status.status(CHILD_A).await.unwrap().ephemeral);
    assert!(status.status(CHILD_B).await.unwrap().ephemeral);
}

fn request(mode: Option<ExecutionMode>) -> GraphRunRequest {
    GraphRunRequest {
        root_id: TASK_ID.to_owned(),
        access: GraphAccess::caller_roots(PROJECT_ID, [TASK_ID]),
        mode,
        provider_override: None,
    }
}

pub(super) fn trust(directory: &Path) {
    let contract = provider_contract(Provider::Codex);
    let context = DirectoryTrustContext {
        directory,
        trust_file: None,
        executable: None,
    };
    let DirectoryTrustInspection::ApprovalRequired(approval) =
        contract.inspect_directory_trust(context)
    else {
        panic!("fresh fixture must require trust");
    };
    assert_eq!(
        contract.prepare_directory_trust(context, Some(&approval)),
        DirectoryTrustPreparation::Prepared
    );
}

pub(super) fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(directory)
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[path = "run_worktree_placement.rs"]
mod placement;
