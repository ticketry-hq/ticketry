use sea_orm::ConnectionTrait;
use serde_json::{json, Value};

use super::{sync, BoardBackend, BoardLink};

#[tokio::test]
async fn classified_board_catalog_and_new_work_items_cross_the_link() {
    let left = BoardBackend::start(1000).await;
    let right = BoardBackend::joined_from(&left, 2000).await;
    left.install_sync(&[&right]).await;

    let project = field(
        &left,
        r#"mutation { create_project(name:"Replication board",slug:"RPL") { id name } }"#,
        json!({}),
        "create_project",
    )
    .await;
    let project_id = &project["id"];
    let state = field(
        &left,
        r##"mutation($p:String!) { create_state(project_id:$p,name:"Needs triage",group:"unstarted",color:"#445566") { id name } }"##,
        json!({"p":project_id}),
        "create_state",
    ).await;
    let task_type = field(
        &left,
        r#"mutation($p:String!) { worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Sync task",level:"task"}) { id name workflowRevision } }"#,
        json!({"p":project_id}),
        "worktrackerIssuetypeCreateOne",
    ).await;
    let module_types = field(
        &left,
        r#"query($p:String!) { worktrackerIssuetype(filters:{projectId:{eq:$p},level:{eq:"module"}}){nodes{id}} }"#,
        json!({"p":project_id}),
        "worktrackerIssuetype",
    ).await;
    let module_type = &module_types["nodes"][0]["id"];
    let first_module = create_module(&left, project_id, module_type, "Module one").await;
    let second_module = create_module(&left, project_id, module_type, "Module two").await;
    let task = field(
        &left,
        "mutation($p:String!,$t:String!,$m:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:\"Ticket one\"){id name}}",
        json!({"p":project_id,"t":task_type["id"],"m":first_module}),
        "create_work_item",
    ).await;

    field(
        &left,
        r#"mutation($i:String!) { update_work_item(id:$i,tag_names:["triage"]) { id } }"#,
        json!({"i":task["id"]}),
        "update_work_item",
    )
    .await;
    field(
        &left,
        "mutation($first:String!,$second:String!){ reorder_module_presentation(module_id:$second,before_id:$first,initial_order_ids:[$first,$second]) { rank } }",
        json!({"first":first_module,"second":second_module}),
        "reorder_module_presentation",
    ).await;
    field(
        &left,
        "mutation($m:String!){update_module_presentation(module_id:$m,tab_hidden:true){tabHidden}}",
        json!({"m":first_module}),
        "update_module_presentation",
    )
    .await;
    field(
        &left,
        "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
        json!({"m":first_module,"path":left.data_directory().display().to_string()}),
        "set_module_link",
    )
    .await;
    field(
        &left,
        "mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:\"Triage this ticket\"){prompt}}",
        json!({"t":task_type["id"],"s":state["id"],"r":task_type["workflowRevision"]}),
        "upsert_issue_type_launch_binding",
    ).await;
    let sprint = field(
        &left,
        r#"mutation($p:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:"Release sprint"}){id name}}"#,
        json!({"p":project_id}),
        "worktrackerSprintCreateOne",
    ).await;
    field(
        &left,
        r#"mutation($s:String!){create_sprint_goal(sprint_id:$s,text:"Ship the board"){id}}"#,
        json!({"s":sprint["id"]}),
        "create_sprint_goal",
    )
    .await;

    // Sprint validation fails after the WorkItem insert and its capture trigger.
    let invalid_sprint = uuid::Uuid::new_v4().to_string();
    let refused = left.graphql(
        "mutation($p:String!,$t:String!,$m:String!,$s:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,sprint_id:$s,name:\"Rolled back\"){id}}",
        json!({"p":project_id,"t":task_type["id"],"m":first_module,"s":invalid_sprint}),
    ).await;
    assert!(!refused["errors"].is_null(), "{refused}");

    let mut link = BoardLink::new();
    // Project catalog defaults can fill a single wire batch.
    for _ in 0..3 {
        sync(&left, &right, &mut link).await;
    }

    const QUERY: &str = r#"
        query BoardRows($p:String!,$s:String!) {
          project:worktrackerProject(filters:{id:{eq:$p}}){nodes{id name}}
          issues:worktrackerIssue(filters:{projectId:{eq:$p}},orderBy:{name:ASC}){nodes{id name parentId}}
          states:worktrackerState(filters:{projectId:{eq:$p}},orderBy:{name:ASC}){nodes{id name}}
          types:worktrackerIssuetype(filters:{projectId:{eq:$p}},orderBy:{name:ASC}){nodes{id name}}
          labels:worktrackerLabel(filters:{name:{eq:"triage"}}){nodes{id name projectId}}
          presentation:worktrackerModulepresentation{nodes{moduleId rank tabHidden}}
          prompts:worktrackerLaunchbinding(filters:{prompt:{eq:"Triage this ticket"}}){nodes{prompt issueTypeId stateId}}
          sprints:worktrackerSprint(filters:{id:{eq:$s}}){nodes{id name}}
          goals:worktrackerSprintGoal(filters:{sprintId:{eq:$s}}){nodes{id text}}
          folders:moduleLinks{nodes{path}}
        }
    "#;
    let variables = json!({"p":project_id,"s":sprint["id"]});
    let a = data(&left, QUERY, variables.clone()).await;
    let b = data(&right, QUERY, variables).await;
    for name in [
        "project", "issues", "states", "types", "labels", "prompts", "sprints", "goals",
    ] {
        assert_eq!(a[name], b[name], "{name}");
    }
    assert_eq!(b["issues"]["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(b["labels"]["nodes"][0]["name"], "triage");
    assert_eq!(b["prompts"]["nodes"][0]["prompt"], "Triage this ticket");
    assert_eq!(b["goals"]["nodes"][0]["text"], "Ship the board");
    let left_presentation = module_presentation(&a, &first_module);
    let right_presentation = module_presentation(&b, &first_module);
    assert_eq!(left_presentation["rank"], right_presentation["rank"]);
    assert_ne!(left_presentation["rank"], "");
    let left_second = module_presentation(&a, &second_module);
    let right_second = module_presentation(&b, &second_module);
    assert_eq!(left_second["rank"], right_second["rank"]);
    assert_eq!(left_presentation["tabHidden"], true);
    assert_eq!(right_presentation["tabHidden"], false);
    assert_eq!(a["folders"]["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(b["folders"]["nodes"], json!([]));
    // A received project has no local ordinary grant yet. Its copied peer
    // still creates immediately from its independent overflow slot.
    let created = field(
        &right,
        r#"mutation($p:String!,$t:String!,$m:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:"Ticket on receiver"){parentId sequenceId}}"#,
        json!({"p":project_id,"t":task_type["id"],"m":first_module}),
        "create_work_item",
    ).await;
    assert_eq!(created["parentId"], first_module);
    assert_eq!(created["sequenceId"], "100001");
}

#[tokio::test]
async fn classification_refuses_an_unknown_table_or_column() {
    for (add, diagnostic) in [
        (
            "CREATE TABLE private_device_fixture (local_value TEXT)",
            "unclassified board table private_device_fixture",
        ),
        (
            "ALTER TABLE worktracker_issue ADD COLUMN local_fixture_path TEXT",
            "board classification drift in worktracker_issue: unclassified [\"local_fixture_path\"]",
        ),
    ] {
        let board = BoardBackend::start(1000).await;
        board.install_sync(&[]).await;
        board.database().execute_unprepared(add).await.unwrap();
        let error = ticketry_board_sync::install(board.database(), board.mac_id())
            .await
            .unwrap_err();
        assert!(error.to_string().contains(diagnostic), "{error}");
    }
}

#[tokio::test]
async fn a_suggestion_syncs_without_copying_its_source_run() {
    let (left, issue, project) = super::baseline().await;
    let right = BoardBackend::joined_from(&left, 2000).await;
    left.install_sync(&[&right]).await;
    let (suggestion, run) = record_suggestion(&left, &issue, &project).await;
    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;
    let received = read_suggestion(&right, &suggestion).await;
    assert_eq!(received["status"], "waiting");
    assert_eq!(received["runId"], run);
    assert!(source_run_is_absent(&right, &run).await);

    let reviewed = field(
        &right,
        r#"mutation($id:String!){update_sprint_suggestion(id:$id, status:"dismissed"){id status runId}}"#,
        json!({"id":suggestion}),
        "update_sprint_suggestion",
    ).await;
    sync(&left, &right, &mut link).await;
    assert_eq!(read_suggestion(&left, &suggestion).await, reviewed);
}

pub(super) async fn record_suggestion(
    board: &BoardBackend,
    issue: &str,
    project: &str,
) -> (String, String) {
    let sprint = field(
        board,
        r#"mutation($p:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:"Suggestion sprint"}){id}}"#,
        json!({"p":project}),
        "worktrackerSprintCreateOne",
    ).await;
    let goal = field(
        board,
        r#"mutation($s:String!){create_sprint_goal(sprint_id:$s,text:"Prepare QA"){id}}"#,
        json!({"s":sprint["id"]}),
        "create_sprint_goal",
    )
    .await;
    use sea_orm::{DbBackend, Statement, TransactionTrait};
    use ticketry_work_management::{record_for_run, RecordSprintSuggestion, SprintStorySuggestion};
    let local_id = |value: &str| uuid::Uuid::parse_str(value).unwrap().simple().to_string();
    let run = uuid::Uuid::new_v4().simple().to_string();
    let sprint = sprint["id"].as_str().unwrap();
    let transaction = board.database().begin().await.unwrap();
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO agent_runs(id, issue_id, status, started_at, ended_at, scope)
         VALUES (?, ?, 'stopped', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'exec')",
            [run.clone().into(), local_id(issue).into()],
        ))
        .await
        .unwrap();
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_sprint SET suggestion_run_id = ? WHERE id = ?",
            [run.clone().into(), local_id(sprint).into()],
        ))
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    let row = record_for_run(
        board.database(),
        project,
        &run,
        RecordSprintSuggestion {
            sprint_id: sprint.to_owned(),
            goal_id: goal["id"].as_str().unwrap().to_owned(),
            story: SprintStorySuggestion::Proposal {
                name: "Build QA".into(),
                epic_id: None,
            },
            reason: "Supports the test goal".into(),
        },
    )
    .await
    .unwrap();
    (row.id, run)
}

pub(super) async fn read_suggestion(board: &BoardBackend, id: &str) -> Value {
    field(
        board,
        r#"query($id:String!){worktrackerSprintSuggestion(filters:{id:{eq:$id}}){nodes{id status runId}}}"#,
        json!({"id":id}),
        "worktrackerSprintSuggestion",
    ).await["nodes"][0].clone()
}

pub(super) async fn source_run_is_absent(board: &BoardBackend, run: &str) -> bool {
    use sea_orm::EntityTrait;
    ticketry_entities::agent_run::Entity::find_by_id(run)
        .one(board.database())
        .await
        .unwrap()
        .is_none()
}

fn module_presentation<'a>(data: &'a Value, module: &Value) -> &'a Value {
    let module = uuid::Uuid::parse_str(module.as_str().unwrap()).unwrap();
    data["presentation"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| uuid::Uuid::parse_str(row["moduleId"].as_str().unwrap()).unwrap() == module)
        .expect("a module's persisted presentation")
}

async fn create_module(board: &BoardBackend, project: &Value, kind: &Value, name: &str) -> Value {
    field(
        board,
        "mutation($p:String!,$t:String!,$n:String!){create_work_item(project_id:$p,issue_type_id:$t,name:$n){id}}",
        json!({"p":project,"t":kind,"n":name}),
        "create_work_item",
    ).await["id"].clone()
}

pub(super) async fn field(
    board: &BoardBackend,
    query: &str,
    variables: Value,
    name: &str,
) -> Value {
    data(board, query, variables).await[name].clone()
}

async fn data(board: &BoardBackend, query: &str, variables: Value) -> Value {
    let response = board.graphql(query, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"].clone()
}
