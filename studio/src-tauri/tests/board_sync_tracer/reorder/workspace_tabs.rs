//! The document registry differs on each Mac even for the same design file.
use super::{
    activate_board_sharing, baseline, field, join, rounds, task, task_type, BoardBackend,
    BoardPersonChoice, Value,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::json;

async fn order(board: &BoardBackend, id: &Value) -> Value {
    field(
        board,
        "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{workspaceTabOrder}}}",
        json!({"id":id}),
        "worktrackerIssue",
    )
    .await["nodes"][0]["workspaceTabOrder"]
        .clone()
}

async fn save(board: &BoardBackend, id: &Value, tabs: Value) {
    let row = field(board, "mutation($id:String!,$tabs:Json!){update_work_item(id:$id,workspace_tab_order:$tabs){workspaceTabOrder}}",
        json!({"id":id,"tabs":tabs}), "update_work_item").await;
    assert_eq!(row["workspaceTabOrder"], tabs);
}

async fn register(
    board: &BoardBackend,
    module: &str,
    id: &Value,
    root: &str,
    path: &str,
) -> String {
    let doc = uuid::Uuid::new_v4().simple().to_string();
    board.database().execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "INSERT INTO design_documents (id,module_id,task_id,scope,root_dir,rel_path,created_at,updated_at)
         VALUES (?,?,?,'task',?,?,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
        [doc.as_str().into(), module.into(), id.as_str().unwrap().into(),root.into(),path.into()],
    )).await.unwrap();
    doc
}

#[tokio::test]
async fn join_and_reorder_use_document_paths_and_retain_undiscovered_slots() {
    let (left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let id = task(&left, &module, &project, &kind["id"], "Tabs").await;
    let document = register(&left, &module, &id, "/first", "notes/plan.md").await;
    let another = register(&left, &module, &id, "/second", "notes/plan.md").await;
    let unusual = register(&left, &module, &id, "/first", r"plan\draft.md").await;
    let control = register(&left, &module, &id, "/first", "draft\nplan.md").await;
    let details = json!({"kind":"details"});
    let local = json!({"kind":"doc", "id":document});
    let shared = json!({"kind":"doc", "id":"path:notes/plan.md"});
    save(
        &left,
        &id,
        json!([local, details, {"kind":"doc", "id":another}, {"kind":"doc", "id":unusual}, {"kind":"doc","id":control}]),
    )
    .await;
    let person = activate_board_sharing(
        left.database(),
        "First Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let right = BoardBackend::start(1_000).await;
    join(&left, &right, &person.person_id).await;
    assert_eq!(order(&right, &id).await, json!([shared, details]));
    rounds(&left, &right, 3).await;
    save(&left, &id, json!([details, local])).await;
    rounds(&left, &right, 2).await;
    assert_eq!(order(&right, &id).await, json!([details, shared]));
    save(&right, &id, json!([shared, details])).await;
    rounds(&left, &right, 2).await;
    assert_eq!(order(&left, &id).await, json!([shared, details]));
    // Lifecycle discovery can append the registered id to an unresolved path.
    let row = field(&left, "mutation($id:String!,$tabs:Json!){update_work_item(id:$id,workspace_tab_order:$tabs){workspaceTabOrder}}",
        json!({"id":id,"tabs":[details,shared,local]}), "update_work_item").await;
    assert_eq!(row["workspaceTabOrder"], json!([details, shared]));
    rounds(&left, &right, 2).await;
    assert_eq!(order(&right, &id).await, json!([details, shared]));
}

#[tokio::test]
async fn pending_pre_15_ticket_writes_replay_without_overwriting_a_newer_tab_order() {
    let (mut left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let id = task(
        &left,
        &module,
        &project,
        &kind["id"],
        "Pending before upgrade",
    )
    .await;
    // Model the on-disk journal as it existed before tab capture was added.
    // Leave the row and change identities intact across the startup refresh.
    left.database()
        .execute_unprepared(
            "UPDATE board_sync_changes SET
            row_json = json_remove(row_json, '$.workspace_tab_order'),
            fields = (SELECT json_group_array(value) FROM json_each(fields)
                      WHERE value <> 'workspace_tab_order')
         WHERE table_name = 'worktracker_issue';
         DELETE FROM board_sync_field_stamps WHERE field = 'workspace_tab_order';",
        )
        .await
        .unwrap();
    left.restart().await;
    rounds(&left, &right, 2).await;
    assert_eq!(order(&right, &id).await, json!([]));
    let tabs = json!([{"kind":"changes"},{"kind":"details"}]);
    save(&right, &id, tabs.clone()).await;
    rounds(&left, &right, 2).await;
    assert_eq!(order(&left, &id).await, tabs);
}
