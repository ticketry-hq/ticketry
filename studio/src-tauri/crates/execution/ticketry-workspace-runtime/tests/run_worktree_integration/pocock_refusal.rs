//! Pocock has no parallel subtree runs: every run-worktree integration entry
//! point refuses before reading Git or the row, and leaves both untouched.
use super::*;
use ticketry_workspace_runtime::VerifiedRunWorktree;

#[tokio::test]
async fn pocock_refuses_every_run_worktree_integration_entry_point() {
    if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return;
    }
    let fixture = Fixture::new().await;
    let child_tip = git(&fixture.child, &["rev-parse", "HEAD"]);
    let refused = "run_worktree_edition_unavailable";
    assert_eq!(
        fixture.service.base_tip("run").await.unwrap_err().code_str(),
        refused
    );
    assert_eq!(
        fixture
            .service
            .verify("run", &fixture.base)
            .await
            .unwrap_err()
            .code_str(),
        refused
    );
    let verified = VerifiedRunWorktree {
        worktree_id: "run".into(),
        base_tip: fixture.base.clone(),
        child_tip: child_tip.clone(),
    };
    assert_eq!(
        fixture
            .service
            .integrate("00000000-0000-0000-0000-000000000030", &verified)
            .await
            .unwrap_err()
            .code_str(),
        refused
    );
    assert_eq!(
        fixture
            .service
            .recover("00000000-0000-0000-0000-000000000030", "run", &fixture.base)
            .await
            .unwrap_err()
            .code_str(),
        refused
    );
    assert_eq!(git(&fixture.repo, &["rev-parse", "main"]), fixture.base);
    assert_eq!(git(&fixture.child, &["rev-parse", "HEAD"]), child_tip);
    assert!(fixture.child.is_dir());
    let row = worktree::Entity::find_by_id("run")
        .one(&fixture.database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, "active");
}
