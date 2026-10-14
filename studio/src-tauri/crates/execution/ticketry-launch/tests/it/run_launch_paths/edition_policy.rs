//! Reopening indexed core rows must respect the compiled edition.
use super::*;

#[tokio::test]
async fn reopening_core_rows_keeps_manual_launches_and_preserves_run_checkouts() {
    for state in ["active", "conflict", "integrated"] {
        let fixture = fixture().await;
        let manual = fixture.index_worktree("active").await;
        let run = fixture.index_child_worktree(state).await;
        let reopened = LaunchPathsService::new(fixture.database.clone());
        let request = serde_json::from_value(task_request(CHILD_TASK)).unwrap();
        let paths = serde_json::to_value(reopened.resolve(request).await.unwrap()).unwrap();
        let core = ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns);
        let expected = if core && state != "integrated" {
            &run
        } else {
            &manual
        };
        assert_eq!(
            paths["working_directory"],
            expected.display().to_string(),
            "{state}"
        );
        assert!(run.is_dir(), "a read must retain the core checkout");
    }
}

#[tokio::test]
async fn reopening_a_top_level_core_row_uses_the_module_checkout_in_pocock() {
    let fixture = fixture().await;
    let run = fixture.index_worktree("active").await;
    fixture
        .database
        .execute_unprepared("UPDATE worktrees SET ephemeral=1")
        .await
        .unwrap();
    let reopened = LaunchPathsService::new(fixture.database.clone());
    let request = serde_json::from_value(task_request(PARENT_TASK)).unwrap();
    let paths = serde_json::to_value(reopened.resolve(request).await.unwrap()).unwrap();
    let core = ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns);
    let expected = if core {
        run.clone()
    } else {
        fixture.module_folder()
    };
    assert_eq!(paths["working_directory"], expected.display().to_string());
    assert!(run.is_dir());
}
