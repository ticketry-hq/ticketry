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
async fn board_reads_are_generated_and_membership_writes_are_named() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    let queries: Vec<_> = object_fields(&sdl, "Query").collect();
    assert!(queries.contains(&concat!(
        "boardMacs(filters: BoardMacsFilterInput, having: BoardMacsHavingInput, ",
        "orderBy: BoardMacsOrderInput, pagination: PaginationInput): BoardMacsConnection!"
    )));
    assert!(
        queries
            .iter()
            .any(|field| field.starts_with("boardPeople(filters:"))
    );
    assert!(
        object_fields(&sdl, "BoardMacsConnection").any(|field| field == "nodes: [BoardMacs!]!")
    );
    let mut mac_fields: Vec<_> = object_fields(&sdl, "BoardMacs").collect();
    mac_fields.sort_unstable();
    assert_eq!(
        mac_fields,
        [
            "id: String!",
            "name: String!",
            "person: BoardPeople",
            "personId: String!"
        ]
    );

    let mut board_writes: Vec<_> = object_fields(&sdl, "Mutation")
        .filter(|field| {
            let name = field.split(['(', ':']).next().unwrap();
            name.to_ascii_lowercase().contains("board") && name != "acknowledge_onboarding"
        })
        .collect();
    board_writes.sort_unstable();
    assert_eq!(
        board_writes,
        [
            "leave_shared_board: Boolean!",
            "remove_board_mac(mac_id: String!): Boolean!"
        ]
    );

    for model in ["BoardMacs", "BoardPeople"] {
        assert!(!sdl.contains(&format!("input {model}InsertInput")));
        assert!(!sdl.contains(&format!("input {model}UpdateInput")));
    }
    assert!(
        object_fields(&sdl, "Mutation")
            .any(|field| field == "update_person(id: String!, name: String!): BoardPeople!")
    );
}

#[tokio::test]
async fn board_join_move_and_pairing_are_private_to_the_desktop_boundary() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    let normalized_sdl = sdl.to_ascii_lowercase().replace('_', "");
    for private in [
        "boardjoin",
        "joinboard",
        "joinsharedboard",
        "boardchatmove",
        "moveboardchat",
        "moveconversation",
        "pairing",
        "pairkey",
        "credential",
        "bearer",
        "secret",
        "accesstoken",
        "sessiontoken",
        "previewticket",
        "rpcticket",
    ] {
        assert!(
            !normalized_sdl.contains(private),
            "desktop-only Board operation or credential is public in GraphQL: {private}"
        );
    }
}

fn object_fields<'a>(sdl: &'a str, object: &str) -> impl Iterator<Item = &'a str> {
    let (_, body) = sdl
        .split_once(&format!("type {object} {{\n"))
        .unwrap_or_else(|| panic!("missing GraphQL object {object}"));
    body.lines().take_while(|line| *line != "}").map(str::trim)
}

#[tokio::test]
async fn the_resume_point_write_derives_identity_instead_of_accepting_a_scope() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    assert!(sdl.contains("resume_point_setting: KeybindingSetting"));
    assert!(sdl.contains("update_resume_point_setting(value: Json!): KeybindingSetting!"));
}

#[tokio::test]
async fn the_launch_choice_write_names_a_target_instead_of_a_setting_row() {
    let sdl = generated_schema_sdl().await.expect("build shipping schema");
    assert!(sdl.contains("launch_choice_setting: KeybindingSetting"));
    assert!(sdl.contains(
        "update_launch_choice_setting(target: String!, value: Json): KeybindingSetting!"
    ));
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
