use serde_json::{json, Value};

use super::{baseline, pair, sync, ticket_delete, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn received_ticket_delete_publishes_the_deletion_fact_and_commits_its_revision() {
    let (left, right, issue, project) = pair().await;
    let previous = project_revision(&right, &project).await;
    let mut feed = right.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");

    ticket_delete::delete(&left, &issue).await;
    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;

    let event = feed.next().await;
    assert_eq!(event["event_kind"], "work_item.deleted");
    assert_eq!(event["subject_kind"], "work_item");
    assert_eq!(event["payload"]["workItemId"], issue.replace('-', ""));
    assert_eq!(event["payload"]["changeKind"], "deleted");
    assert_eq!(event["payload"]["membershipChanged"], true);
    assert_eq!(event["payload"]["revision"], previous + 1);
    assert_eq!(project_revision(&right, &project).await, previous + 1);
    assert!(ticket_delete::read(&right, &issue).await.is_none());

    let cursor = right.events().high_water().await.unwrap();
    sync(&left, &right, &mut link).await;
    assert_eq!(right.events().high_water().await.unwrap(), cursor);
    assert_eq!(project_revision(&right, &project).await, previous + 1);
}

#[tokio::test]
async fn received_workflow_state_fact_describes_the_merged_row() {
    let (left, _, project) = baseline().await;
    let state = field(
        &left,
        r##"mutation($p:String!){create_state(project_id:$p,name:"Peer state",group:"unstarted",color:"#445566"){id}}"##,
        json!({"p":project}),
        "create_state",
    )
    .await["id"]
        .clone();
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;

    field(
        &right,
        r##"mutation($id:String!){update_state(id:$id,color:"#abcdef"){id}}"##,
        json!({"id":state}),
        "update_state",
    )
    .await;
    field(
        &left,
        r#"mutation($id:String!){update_state(id:$id,name:"Renamed by peer"){id}}"#,
        json!({"id":state}),
        "update_state",
    )
    .await;

    let mut feed = right.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");
    sync(&left, &right, &mut BoardLink::new()).await;

    let event = feed.next().await;
    let saved = field(
        &right,
        "query($id:String!){worktrackerState(filters:{id:{eq:$id}}){nodes{name color group sortOrder}}}",
        json!({"id":state}),
        "worktrackerState",
    )
    .await["nodes"][0]
        .clone();
    let stored_id = state.as_str().unwrap().replace('-', "");
    assert_eq!(event["event_kind"], "workflow_state.changed");
    assert_eq!(event["subject_id"], stored_id);
    assert_eq!(event["payload"]["changeKind"], "updated");
    assert_eq!(saved["name"], "Renamed by peer");
    assert_eq!(saved["color"], "#abcdef");
    assert_eq!(
        event["payload"]["state"],
        json!({
            "id": stored_id,
            "project_id": project.replace('-', ""),
            "name": saved["name"],
            "color": saved["color"],
            "group": saved["group"],
            "sort_order": saved["sortOrder"],
        }),
    );
}

#[tokio::test]
async fn received_sprint_reorder_publishes_the_committed_rank_and_revision() {
    let (left, _, project) = baseline().await;
    let first = create_sprint(&left, &project, "First Sprint").await;
    let second = create_sprint(&left, &project, "Second Sprint").await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let previous = project_revision(&right, &project).await;
    let mut feed = right.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");

    let reordered = field(
        &left,
        "mutation($id:String!,$after:String!){reorder_sprint(sprint_id:$id,after_id:$after){rank}}",
        json!({"id":second,"after":first}),
        "reorder_sprint",
    )
    .await;
    sync(&left, &right, &mut BoardLink::new()).await;

    let event = feed.next().await;
    let saved = field(
        &right,
        "query($id:String!){worktrackerSprint(filters:{id:{eq:$id}}){nodes{rank}}}",
        json!({"id":second}),
        "worktrackerSprint",
    )
    .await;
    assert_eq!(event["event_kind"], "sprint.changed");
    assert_eq!(event["subject_kind"], "sprint");
    assert_eq!(
        event["payload"]["sprintId"],
        second.as_str().unwrap().replace('-', "")
    );
    assert_eq!(event["payload"]["projectId"], project.replace('-', ""));
    assert_eq!(event["payload"]["changeKind"], "reordered");
    assert_eq!(event["payload"]["rank"], reordered["rank"]);
    assert_eq!(event["payload"]["rank"], saved["nodes"][0]["rank"]);
    assert_eq!(event["payload"]["revision"], previous + 1);
    assert_eq!(project_revision(&right, &project).await, previous + 1);
}

async fn create_sprint(board: &BoardBackend, project: &str, name: &str) -> Value {
    field(
        board,
        "mutation($p:String!,$name:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:$name}){id}}",
        json!({"p":project,"name":name}),
        "worktrackerSprintCreateOne",
    )
    .await["id"]
        .clone()
}

async fn project_revision(board: &BoardBackend, project: &str) -> i64 {
    field(
        board,
        "query($id:String!){worktrackerProject(filters:{id:{eq:$id}}){nodes{stateRevision}}}",
        json!({"id":project}),
        "worktrackerProject",
    )
    .await["nodes"][0]["stateRevision"]
        .as_i64()
        .unwrap()
}
