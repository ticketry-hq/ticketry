use ticketry_graphql_schema::generated_schema_sdl;

#[tokio::test]
async fn sprint_planning_raw_generated_writes_remain_private() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    for (query, model) in [
        ("worktrackerSprint", "WorktrackerSprint"),
        ("worktrackerSprintGoal", "WorktrackerSprintGoal"),
        ("worktrackerSprintSuggestion", "WorktrackerSprintSuggestion"),
    ] {
        assert!(
            sdl.contains(&format!("{query}(filters:")),
            "missing public generated query {query}"
        );
        for operation in ["CreateMany", "CreateBatch", "Update", "Delete"] {
            let mutation = format!("{query}{operation}(");
            assert!(
                !sdl.contains(&mutation),
                "protected raw mutation is public: {mutation}"
            );
        }
        assert!(
            !sdl.contains(&format!("input {model}UpdateInput {{")),
            "protected raw input is public: {model}UpdateInput"
        );
    }
}

#[tokio::test]
async fn suggestion_update_returns_the_generated_model_and_keeps_create_delete_private() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    let mutation = sdl
        .lines()
        .find(|line| line.trim_start().starts_with("update_sprint_suggestion("))
        .expect("missing suggestion update");
    for field in [
        "id: String!",
        "status: String!",
        "proposed_name: String",
        "): WorktrackerSprintSuggestion",
    ] {
        assert!(
            mutation.contains(field),
            "incorrect restricted suggestion contract: {mutation}"
        );
    }
    assert!(!sdl.contains("worktrackerSprintSuggestionCreateOne("));
    assert!(!sdl.contains("delete_sprint_suggestion("));
}

#[tokio::test]
async fn ticket_history_has_a_generated_query_and_no_public_write() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    assert!(sdl.contains("worktrackerTicketHistory(filters:"));
    assert!(sdl.contains("type WorktrackerTicketHistory {"));
    for suffix in ["CreateOne", "CreateBatch", "CreateMany", "Update", "Delete"] {
        assert!(!sdl.contains(&format!("worktrackerTicketHistory{suffix}(")));
    }
    assert!(!sdl.contains("input WorktrackerTicketHistoryUpdateInput {"));
}

#[tokio::test]
async fn board_people_and_macs_expose_only_the_name_bound_person_write() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    for query in ["boardPeople", "boardMacs"] {
        assert!(sdl.contains(&format!("{query}(filters:")));
        for suffix in ["CreateOne", "CreateBatch", "CreateMany", "Update", "Delete"] {
            assert!(!sdl.contains(&format!("{query}{suffix}(")));
        }
    }
    assert!(sdl.contains("update_person(id: String!, name: String!): BoardPeople!"));
}

#[tokio::test]
async fn the_resume_point_write_derives_identity_instead_of_accepting_a_scope() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    assert!(sdl.contains("resume_point_setting: KeybindingSetting"));
    assert!(sdl.contains("update_resume_point_setting(value: Json!): KeybindingSetting!"));
}

#[tokio::test]
async fn the_background_write_is_bound_to_one_mac_and_one_boolean() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    assert!(sdl.contains("background_setting: KeybindingSetting"));
    assert!(sdl.contains("update_background_setting(enabled: Boolean!): KeybindingSetting!"));
}

#[tokio::test]
async fn sprint_goal_reorder_binds_the_sprint_and_order_only() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    let operation = sdl
        .lines()
        .find(|line| line.trim_start().starts_with("reorder_sprint_goals("))
        .expect("missing Sprint Goal order contract");
    assert!(operation.contains("sprint_id: String!"));
    assert!(operation.contains("ordered_ids: [String!]!"));
    assert!(!operation.contains("text:"));
    assert!(!operation.contains("position:"));
}
