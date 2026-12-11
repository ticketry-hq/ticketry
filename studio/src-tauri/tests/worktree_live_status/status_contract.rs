//! The computed status view is a public read contract, not a write input.

#[tokio::test]
async fn worktree_status_exposes_recorded_metadata_without_generated_writes() {
    let sdl = ticketry_graphql_schema::generated_schema_sdl()
        .await
        .expect("build the shipping GraphQL schema");
    let view = sdl
        .split("type WorktreeStatusView {")
        .nth(1)
        .expect("the status view is registered")
        .split('}')
        .next()
        .unwrap();
    for field in [
        "base_branch: String",
        "base_commit: String",
        "ephemeral: Boolean!",
        "state: String",
    ] {
        assert!(view.contains(field), "missing public status field: {field}");
    }
    for mutation in [
        "worktreesCreateOne",
        "worktreesCreateBatch",
        "worktreesUpdate",
        "worktreesDelete",
    ] {
        assert!(
            !sdl.contains(mutation),
            "server-owned metadata must remain protected: {mutation}"
        );
    }
}

#[tokio::test]
async fn an_integrated_child_keeps_its_recorded_status_metadata() {
    use super::*;

    let fixture = fixture().await;
    index_worktree(&fixture, "integrated").await;
    let writer = Database::connect(format!(
        "sqlite:{}?mode=rw",
        fixture.directory.path().join("state.db").display()
    ))
    .await
    .expect("open fixture writer");
    writer
        .execute_unprepared(&format!(
            "UPDATE worktrees SET task_id='{CHILD_TASK}', ephemeral=1"
        ))
        .await
        .expect("seed a child-owned integrated record");
    let status = fixture.worktree(CHILD_TASK).await;
    // A child-owned run worktree is a core-edition row; Pocock keeps it
    // retained but hidden, so the child reads as having no checkout.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        assert_eq!(status["kind"], "none");
        assert_eq!(status["state"], serde_json::Value::Null);
        assert_eq!(status["ephemeral"], false);
        return;
    }
    assert_eq!(status["state"], "integrated");
    assert_eq!(status["ephemeral"], true);
    assert_eq!(status["base_branch"], "main");
    assert_eq!(status["base_commit"], fixture.base_commit);
    assert_eq!(
        status["top_level_task_id"],
        "60000000-0000-0000-0000-000000000002"
    );
    assert_eq!(status["is_shared"], false);
}
