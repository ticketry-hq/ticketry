use serde_json::{json, Value};

use super::{
    add_transition, baseline, field, find_prompt, find_transition, pair, revision, set_prompt,
    state, sync, task_type, BoardBackend, BoardLink,
};

#[tokio::test]
async fn offline_workflow_removals_lose_to_unseen_edits_and_slots_can_be_recreated() {
    for edit_millis in [10_000, 30_000] {
        let (left, _, project) = baseline().await;
        let kind = task_type(&left, &project).await["id"].clone();
        let from = state(&left, &project, "Workflow start").await;
        let to = state(&left, &project, "Workflow destination").await;
        set_start(&left, &kind, &from).await;
        add_transition(&left, &kind, &from, &to).await;
        set_prompt(&left, &kind, &to, "Original launch policy", false).await;
        let right = pair(&left).await;
        let mut link = BoardLink::new();

        left.set_clock_millis(20_000).await;
        right.set_clock_millis(edit_millis).await;
        // Removing the only edge prunes the destination's launch binding.
        remove_edge(&left, &kind, &from, &to).await;
        assert_slot_absent(&left, &kind).await;
        let edited_edge = edit_edge(&right, &kind, &from, &to, revision(&right, &kind).await).await;
        assert!(edited_edge["errors"].is_null(), "{edited_edge}");
        set_prompt(&right, &kind, &to, "Unseen launch edit", true).await;
        let right_revision = revision(&right, &kind).await;
        let before_restore = revision(&left, &kind).await.as_i64().unwrap();

        sync(&left, &right, &mut link).await;
        for board in [&left, &right] {
            assert_eq!(
                find_transition(board, &from, &to).await["agentAllowed"],
                false
            );
            assert_eq!(
                find_prompt(board, "Unseen launch edit").await["requiredSkills"],
                json!(["tdd"])
            );
        }
        assert_eq!(revision(&left, &kind).await, before_restore + 2);
        assert_eq!(revision(&right, &kind).await, right_revision);

        remove_edge(&left, &kind, &from, &to).await;
        sync(&left, &right, &mut link).await;
        assert_slot_absent(&left, &kind).await;
        assert_slot_absent(&right, &kind).await;

        add_transition(&right, &kind, &from, &to).await;
        set_prompt(&right, &kind, &to, "Recreated launch policy", false).await;
        sync(&right, &left, &mut link).await;
        let left_revision = revision(&left, &kind).await;
        sync(&left, &right, &mut link).await;
        assert_eq!(revision(&left, &kind).await, left_revision);
        for board in [&left, &right] {
            assert_eq!(
                find_transition(board, &from, &to).await["agentAllowed"],
                true
            );
            assert_eq!(
                find_prompt(board, "Recreated launch policy").await["requiredSkills"],
                json!([])
            );
        }
    }
}

#[tokio::test]
async fn replicated_workflow_changes_advance_the_receivers_guard() {
    let (left, _, project) = baseline().await;
    let right = pair(&left).await;
    let mut link = BoardLink::new();
    let kind = task_type(&left, &project).await["id"].clone();
    let from = state(&left, &project, "Local guard start").await;
    let to = state(&left, &project, "Local guard destination").await;
    assert_eq!(revision(&left, &kind).await, 0);
    sync(&left, &right, &mut link).await;
    assert_eq!(revision(&right, &kind).await, 1);

    set_start(&left, &kind, &from).await;
    add_transition(&left, &kind, &from, &to).await;
    set_prompt(&left, &kind, &to, "Guarded prompt", false).await;
    sync(&left, &right, &mut link).await;
    assert_eq!(revision(&left, &kind).await, 3);
    assert_eq!(revision(&right, &kind).await, 4);

    let stale = revision(&right, &kind).await;
    let edited = edit_edge(&left, &kind, &from, &to, revision(&left, &kind).await).await;
    assert!(edited["errors"].is_null(), "{edited}");
    sync(&left, &right, &mut link).await;
    assert_eq!(revision(&right, &kind).await, 5);
    let refused = edit_edge(&right, &kind, &from, &to, stale).await;
    assert!(
        refused["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("revision is stale"),
        "{refused}"
    );
}

#[tokio::test]
async fn join_installs_a_local_workflow_guard_and_keeps_removed_policy_absent() {
    let (source, _, project) = baseline().await;
    let kind = task_type(&source, &project).await["id"].clone();
    let from = state(&source, &project, "Joined workflow start").await;
    let to = state(&source, &project, "Joined workflow destination").await;
    let actor = ticketry_work_management::activate_board_sharing(
        source.database(),
        "Workflow source",
        ticketry_settings::BoardPersonChoice::new_person("Workflow owner"),
    )
    .await
    .unwrap();
    set_start(&source, &kind, &from).await;
    add_transition(&source, &kind, &from, &to).await;
    set_prompt(&source, &kind, &to, "Removed before join", false).await;
    remove_edge(&source, &kind, &from, &to).await;
    assert_eq!(revision(&source, &kind).await, 4);

    let receiver = BoardBackend::start(1000).await;
    super::super::join::join(&source, &receiver, &actor.person_id).await;
    assert_eq!(revision(&receiver, &kind).await, 1);
    assert_slot_absent(&receiver, &kind).await;
    let mut link = BoardLink::new();
    for _ in 0..4 {
        sync(&source, &receiver, &mut link).await;
    }
    assert_slot_absent(&receiver, &kind).await;
    assert_eq!(revision(&receiver, &kind).await, 1);

    add_transition(&source, &kind, &from, &to).await;
    set_prompt(&source, &kind, &to, "Added after join", false).await;
    sync(&source, &receiver, &mut link).await;
    assert_eq!(revision(&receiver, &kind).await, 3);
    assert_eq!(
        find_transition(&receiver, &from, &to).await["agentAllowed"],
        true
    );
    assert!(find_prompt(&receiver, "Added after join").await["id"].is_number());
}

async fn set_start(board: &BoardBackend, kind: &Value, state: &Value) {
    field(
        board,
        "mutation($t:String!,$s:String!,$r:Int!){update_issue_type(id:$t,start_state_id:$s,workflow_revision:$r){id}}",
        json!({"t":kind,"s":state,"r":revision(board,kind).await}),
        "update_issue_type",
    ).await;
}

async fn remove_edge(board: &BoardBackend, kind: &Value, from: &Value, to: &Value) {
    field(
        board,
        "mutation($t:String!,$f:String!,$to:String!,$r:Int!){delete_issue_type_transition(issue_type_id:$t,from_state_id:$f,to_state_id:$to,workflow_revision:$r)}",
        json!({"t":kind,"f":from,"to":to,"r":revision(board,kind).await}),
        "delete_issue_type_transition",
    ).await;
}

async fn edit_edge(
    board: &BoardBackend,
    kind: &Value,
    from: &Value,
    to: &Value,
    revision: Value,
) -> Value {
    board.graphql(
        "mutation($t:String!,$f:String!,$to:String!,$r:Int!){update_issue_type_transition(issue_type_id:$t,from_state_id:$f,to_state_id:$to,workflow_revision:$r,agent_allowed:false,handoff:false){id}}",
        json!({"t":kind,"f":from,"to":to,"r":revision}),
    ).await
}

async fn assert_slot_absent(board: &BoardBackend, kind: &Value) {
    let result = board
        .graphql(
            "query($t:String!){
            worktrackerIssuetypetransition(filters:{issueTypeId:{eq:$t}}){nodes{id}}
            worktrackerLaunchbinding(filters:{issueTypeId:{eq:$t}}){nodes{id}}
        }",
            json!({"t":kind}),
        )
        .await;
    assert!(result["errors"].is_null(), "{result}");
    assert_eq!(
        result["data"]["worktrackerIssuetypetransition"]["nodes"],
        json!([])
    );
    assert_eq!(
        result["data"]["worktrackerLaunchbinding"]["nodes"],
        json!([])
    );
}
