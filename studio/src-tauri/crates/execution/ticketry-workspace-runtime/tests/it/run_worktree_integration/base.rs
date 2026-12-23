use super::*;

#[tokio::test]
async fn conflicted_base_rebase_blocks_while_git_has_detached_head() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) { return; }
    let fixture = Fixture::new().await;
    std::fs::write(fixture.child.join("base"), "child change\n").unwrap();
    git(&fixture.child, &["add", "base"]);
    git(&fixture.child, &["commit", "-m", "child conflicts"]);
    std::fs::write(fixture.repo.join("base"), "owner change\n").unwrap();
    git(&fixture.repo, &["add", "base"]);
    git(&fixture.repo, &["commit", "-m", "owner conflicts"]);
    let base = git(&fixture.repo, &["rev-parse", "main"]);
    let conflict = Command::new("git")
        .arg("-C")
        .arg(&fixture.repo)
        .args(["rebase", "child"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    let error = fixture.service.base_tip("run").await.unwrap_err();
    assert_eq!(error.code_str(), "run_worktree_base_operation_in_progress");
    git(&fixture.repo, &["rebase", "--abort"]);
    assert_eq!(fixture.service.base_tip("run").await.unwrap(), base);
}
