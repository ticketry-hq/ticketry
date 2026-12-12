use serde_json::{json, Value};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::{
    baseline,
    join::join,
    join_fence::rounds,
    pair,
    relationships::{state, task, task_type},
    sync,
    whole_board::field,
    BoardBackend, BoardLink,
};

#[path = "reorder/issue_types.rs"]
mod issue_types;
#[path = "reorder/workspace_tabs.rs"]
mod workspace_tabs;

#[path = "reorder/sprint_starts.rs"]
mod sprint_starts;

#[tokio::test]
async fn the_retained_board_accepts_repeated_reorders_after_leave() {
    let (source, _, project) = baseline().await;
    state(&source, &project, "Retained state").await;
    activate_board_sharing(
        source.database(),
        "First Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    assert!(ticketry_work_management::leave_board(source.database())
        .await
        .unwrap());
    let mut order = states(&source, &project).await;
    assert!(order.len() > 1);
    for _ in 0..2 {
        order.rotate_left(1);
        reorder_states(&source, &project, &order).await;
        assert_eq!(states(&source, &project).await, order);
    }
}

#[tokio::test]
async fn later_whole_reorder_overrides_unchanged_positions_too() {
    let (left, _, project) = baseline().await;
    for label in [
        "First order state",
        "Second order state",
        "Third order state",
    ] {
        state(&left, &project, label).await;
    }
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let original = states(&left, &project).await;
    assert!(original.len() >= 3);
    let mut earlier = original.clone();
    earlier.swap(0, 1);
    let mut later = original.clone();
    later.swap(1, 2);
    // The left harness has the higher clock. It intentionally leaves the
    // first row where it was, while the lower-clock edit moves that row.
    reorder_states(&right, &project, &earlier).await;
    reorder_states(&left, &project, &later).await;
    sync(&left, &right, &mut BoardLink::new()).await;
    assert_eq!(states(&left, &project).await, later);
    assert_eq!(states(&right, &project).await, later);
}

#[tokio::test]
async fn an_order_group_split_across_batches_is_applied_completely() {
    let (source, _, project) = baseline().await;
    // A sync round can carry at most 128 changes.
    for index in 0..129 {
        state(&source, &project, &format!("Split order state {index}")).await;
    }
    let person = activate_board_sharing(
        source.database(),
        "Reordering Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let peer = BoardBackend::start(1_000).await;
    join(&source, &peer, &person.person_id).await;
    rounds(&source, &peer, 3).await;

    let original = state_positions(&peer, &project).await;
    assert!(original.len() > 128);
    let mut reordered: Vec<_> = original.iter().map(|row| row["id"].clone()).collect();
    reordered.rotate_left(1);
    reorder_states(&source, &project, &reordered).await;
    let expected = state_positions(&source, &project).await;
    assert_eq!(expected.len(), reordered.len());
    for (position, (row, id)) in expected.iter().zip(&reordered).enumerate() {
        assert_eq!(&row["id"], id);
        assert_eq!(row["sortOrder"], position, "position of {id}");
    }

    rounds(&source, &peer, 1).await;
    let partial = state_positions(&peer, &project).await;
    assert_ne!(
        partial, original,
        "the first batch must apply some positions"
    );
    assert_ne!(
        partial, expected,
        "the first batch must leave positions pending"
    );
    rounds(&source, &peer, 1).await;
    assert_eq!(state_positions(&peer, &project).await, expected);
}

#[tokio::test]
async fn offline_equal_ticket_ranks_converge_and_rebalance_through_reorder() {
    let (left, right, module, project) = pair().await;
    let mut link = BoardLink::new();
    let kind = task_type(&left, &project).await;
    let anchor = task(&left, &module, &project, &kind["id"], "Anchor").await;
    let first = task(&left, &module, &project, &kind["id"], "First").await;
    let second = task(&left, &module, &project, &kind["id"], "Second").await;
    sync(&left, &right, &mut link).await;

    reorder_ticket(&left, &first, None, Some(&anchor)).await;
    reorder_ticket(&right, &second, None, Some(&anchor)).await;
    sync(&left, &right, &mut link).await;
    let ordered = tickets(&left, &module).await;
    assert_eq!(ordered, tickets(&right, &module).await);
    assert_eq!(ordered[0]["rank"], ordered[1]["rank"]);
    assert_ne!(ordered[1]["rank"], ordered[2]["rank"]);
    assert!(ordered[0]["id"].as_str() < ordered[1]["id"].as_str());

    reorder_ticket(
        &left,
        &anchor,
        Some(&ordered[0]["id"]),
        Some(&ordered[1]["id"]),
    )
    .await;
    sync(&left, &right, &mut link).await;
    let rebalanced = tickets(&left, &module).await;
    assert_eq!(rebalanced, tickets(&right, &module).await);
    assert_eq!(rebalanced[1]["id"], anchor);
    assert_ne!(rebalanced[0]["rank"], rebalanced[1]["rank"]);
    assert_ne!(rebalanced[1]["rank"], rebalanced[2]["rank"]);
}

async fn reorder_states(board: &BoardBackend, project: &str, ids: &[Value]) {
    field(
        board,
        "mutation($p:String!,$ids:[String!]!){reorder_states(project_id:$p,ordered_ids:$ids){id}}",
        json!({"p":project,"ids":ids}),
        "reorder_states",
    )
    .await;
}

async fn states(board: &BoardBackend, project: &str) -> Vec<Value> {
    state_positions(board, project)
        .await
        .into_iter()
        .map(|row| row["id"].clone())
        .collect()
}

async fn state_positions(board: &BoardBackend, project: &str) -> Vec<Value> {
    let rows = field(
        board,
        "query($p:String!){worktrackerState(filters:{projectId:{eq:$p}},pagination:{offset:{offset:0,limit:200}}){nodes{id sortOrder}}}",
        json!({"p":project}),
        "worktrackerState",
    )
    .await;
    let mut ordered = rows["nodes"].as_array().unwrap().clone();
    ordered.sort_by(|left, right| {
        left["sortOrder"]
            .as_i64()
            .cmp(&right["sortOrder"].as_i64())
            .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
    });
    ordered
}

async fn reorder_ticket(
    board: &BoardBackend,
    id: &Value,
    before: Option<&Value>,
    after: Option<&Value>,
) {
    field(
        board,
        "mutation($id:String!,$b:String,$a:String){reorder_work_item(id:$id,before_id:$b,after_id:$a){id}}",
        json!({"id":id,"b":before,"a":after}),
        "reorder_work_item",
    )
    .await;
}

async fn tickets(board: &BoardBackend, module: &str) -> Vec<Value> {
    let rows = field(
        board,
        "query($m:String!){worktrackerIssue(filters:{parentId:{eq:$m}}){nodes{id rank}}}",
        json!({"m":module}),
        "worktrackerIssue",
    )
    .await;
    let mut ordered = rows["nodes"].as_array().unwrap().clone();
    ordered.sort_by(|left, right| {
        left["rank"]
            .as_str()
            .cmp(&right["rank"].as_str())
            .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
    });
    ordered
}

#[tokio::test]
async fn later_sprint_goal_order_wins_as_one_list_after_offline_edits() {
    let (left, _, project) = baseline().await;
    let sprint = field(
        &left,
        r#"mutation($p:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:"Reorder sprint"}){id}}"#,
        json!({"p":project}),
        "worktrackerSprintCreateOne",
    )
    .await["id"]
        .clone();
    let mut original = Vec::new();
    for name in ["First goal", "Second goal", "Third goal"] {
        original.push(field(
            &left,
            r#"mutation($s:String!,$name:String!){create_sprint_goal(sprint_id:$s,text:$name){id}}"#,
            json!({"s":sprint,"name":name}),
            "create_sprint_goal",
        ).await["id"].clone());
    }
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;

    let mut earlier = original.clone();
    earlier.swap(0, 1);
    let mut later = original;
    later.swap(1, 2);
    for (board, ids) in [(&right, &earlier), (&left, &later)] {
        field(
            board,
            r#"mutation($s:String!,$ids:[String!]!){reorder_sprint_goals(sprint_id:$s,ordered_ids:$ids){id}}"#,
            json!({"s":sprint,"ids":ids}),
            "reorder_sprint_goals",
        ).await;
    }
    sync(&left, &right, &mut BoardLink::new()).await;
    for board in [&left, &right] {
        let query = field(
            board,
            r#"query($s:String!){worktrackerSprintGoal(filters:{sprintId:{eq:$s}}){nodes{id position}}}"#,
            json!({"s":sprint}),
            "worktrackerSprintGoal",
        ).await;
        let mut goals = query["nodes"].as_array().unwrap().clone();
        goals.sort_by_key(|row| row["position"].as_i64().unwrap());
        let saved = goals
            .into_iter()
            .map(|row| row["id"].clone())
            .collect::<Vec<_>>();
        assert_eq!(saved, later);
    }
}
