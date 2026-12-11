use super::{baseline, edit, pair, sync, BoardBackend, BoardLink, Value};
use serde_json::json;

#[path = "ticket_history/paging.rs"]
mod paging;

pub(super) async fn history(board: &BoardBackend, id: &str) -> Vec<Value> {
    let response = board
        .graphql(
            "query($id:String!){ worktrackerTicketHistory(filters:{issueId:{eq:$id}},orderBy:{occurredAt:DESC,id:DESC}){
                nodes{id kind field winningValue replacedValue winningMacId replacedMacId winningMacName winningPersonLabel}
            }}",
            json!({ "id": id.replace('-', "") }),
        )
        .await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"]["worktrackerTicketHistory"]["nodes"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn concurrent_field_edits_write_one_history_line_on_every_board() {
    let (left, right, id, _project) = pair().await;
    let mut link = BoardLink::new();
    assert!(history(&left, &id).await.is_empty());
    edit(&left, &id, Some("Winner"), Some("Shared description")).await;
    edit(&right, &id, Some("Replaced"), Some("Shared description")).await;
    sync(&left, &right, &mut link).await;
    sync(&left, &right, &mut link).await;
    let lines = history(&left, &id).await;
    assert_eq!(lines, history(&right, &id).await);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["kind"], "settlement");
    assert_eq!(lines[0]["field"], "name");
    assert_eq!(lines[0]["winningValue"], "Winner");
    assert_eq!(lines[0]["replacedValue"], "Replaced");
    assert_eq!(lines[0]["winningMacId"], left.mac_id());
    assert_eq!(lines[0]["replacedMacId"], right.mac_id());

    // This editor has now seen the winning value, despite the slower clock.
    right.set_clock_millis(1).await;
    edit(&right, &id, Some("A later edit"), None).await;
    sync(&left, &right, &mut link).await;
    sync(&left, &right, &mut link).await;
    assert_eq!(history(&left, &id).await, lines);
    assert_eq!(history(&right, &id).await, lines);
}

#[tokio::test]
async fn a_late_offline_revision_replaces_the_provisional_settlement_after_restart() {
    let (mut left, right, id, _project) = pair().await;
    edit(&right, &id, Some("Early offline version"), None).await;
    edit(&left, &id, Some("Competing offline version"), None).await;
    // Delay the author's final name beyond the 128-row transport frame
    // without making that author observe the competing name.
    for index in 0..128 {
        edit(
            &right,
            &id,
            None,
            Some(&format!("Offline description {index}")),
        )
        .await;
    }
    right.set_clock_millis(3_000).await;
    edit(&right, &id, Some("Final offline version"), None).await;

    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;
    let first_frame = history(&left, &id).await;
    assert_eq!(first_frame.len(), 1);
    assert_eq!(first_frame[0]["winningValue"], "Competing offline version");
    assert_eq!(first_frame[0]["replacedValue"], "Early offline version");
    let fully_observed = history(&right, &id).await;
    assert_eq!(fully_observed.len(), 1);
    assert_eq!(fully_observed[0]["winningValue"], "Final offline version");
    assert_eq!(
        fully_observed[0]["replacedValue"],
        "Competing offline version"
    );

    left.restart().await;
    sync(&left, &right, &mut link).await;
    sync(&left, &right, &mut link).await;
    assert_eq!(history(&left, &id).await, fully_observed);
    assert_eq!(history(&right, &id).await, fully_observed);
}

async fn query(board: &BoardBackend, document: &str, variables: Value, key: &str) -> Value {
    let response = board.graphql(document, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"][key].clone()
}

#[tokio::test]
async fn an_authored_state_move_appears_in_history_on_both_boards() {
    let (left, module_id, project) = baseline().await;
    let mut states = Vec::new();
    for (name, group) in [
        ("History queue", "unstarted"),
        ("History review", "started"),
    ] {
        let state = query(
            &left,
            "mutation($p:String!,$n:String!,$g:String!){create_state(project_id:$p,name:$n,group:$g){id}}",
            json!({"p":project,"n":name,"g":group}),
            "create_state",
        )
        .await;
        states.push(state["id"].clone());
    }
    let issue_type = query(
        &left,
        r#"mutation($p:String!){x:worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"History task",level:"task"}){id workflowRevision}}"#,
        json!({"p":project}),
        "x",
    )
    .await;
    let kind = &issue_type["id"];
    let issue_type = query(
        &left,
        "mutation($k:String!,$s:String!,$v:Int!){update_issue_type(id:$k,start_state_id:$s,workflow_revision:$v){id workflowRevision}}",
        json!({"k":kind,"s":states[0],"v":issue_type["workflowRevision"]}),
        "update_issue_type",
    )
    .await;
    query(
        &left,
        "mutation($k:String!,$a:String!,$b:String!,$v:Int!){create_issue_type_transition(issue_type_id:$k,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:false,workflow_revision:$v){id}}",
        json!({"k":kind,"a":states[0],"b":states[1],"v":issue_type["workflowRevision"]}),
        "create_issue_type_transition",
    )
    .await;
    let ticket = query(
        &left,
        r#"mutation($p:String!,$k:String!,$m:String!){create_work_item(project_id:$p,issue_type_id:$k,parent_id:$m,name:"Ticket history"){id}}"#,
        json!({"p":project,"k":kind,"m":module_id}),
        "create_work_item",
    )
    .await;
    let id = ticket["id"].as_str().unwrap();
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    ticketry_settings::assign_board_person(
        left.database(),
        "State editor Mac",
        ticketry_settings::BoardPersonChoice::new_person("State editor"),
    )
    .await
    .unwrap();
    query(
        &left,
        "mutation($id:String!,$state:String!){update_work_item(id:$id,state_id:$state){id}}",
        json!({"id":id,"state":states[1]}),
        "update_work_item",
    )
    .await;
    let entries = history(&left, id).await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["kind"], "state_move");
    assert_eq!(entries[0]["replacedValue"], "History queue");
    assert_eq!(entries[0]["winningValue"], "History review");
    assert_eq!(entries[0]["winningMacId"], left.mac_id());
    assert_eq!(entries[0]["winningMacName"], "State editor Mac");
    assert_eq!(entries[0]["winningPersonLabel"], "State editor");
    sync(&left, &right, &mut BoardLink::new()).await;
    assert_eq!(history(&right, id).await, entries);
}
