use serde_json::{json, Value};

use super::{baseline, sync, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn blocker_edges_merge_by_pair_and_publish_on_both_boards() {
    let (left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let first = task(&left, &module, &project, &kind["id"], "First").await;
    let second = task(&left, &module, &project, &kind["id"], "Second").await;
    let third = task(&left, &module, &project, &kind["id"], "Third").await;
    let right = pair(&left).await;
    let mut link = BoardLink::new();

    let mut left_feed = left.status(&project, None);
    let mut right_feed = right.status(&project, None);
    for feed in [&mut left_feed, &mut right_feed] {
        assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
        assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");
    }
    set_blockers(&left, &first, &[&second]).await;
    sync(&left, &right, &mut link).await;
    for feed in [&mut left_feed, &mut right_feed] {
        let event = feed.next().await;
        assert_eq!(event["event_kind"], "work_item.changed");
        assert!(same_uuid(&event["work_item_id"], &first));
    }
    for board in [&left, &right] {
        let edges = blockers(board).await;
        assert_eq!(edges.len(), 1);
        assert!(has_edge(&edges, &first, &second));
    }

    set_blockers(&left, &first, &[&second, &third]).await;
    set_blockers(&right, &first, &[&second, &third]).await;
    sync(&left, &right, &mut link).await;
    for board in [&left, &right] {
        let edges = blockers(board).await;
        assert_eq!(edges.len(), 2);
        assert!(has_edge(&edges, &first, &second));
        assert!(has_edge(&edges, &first, &third));
    }

    set_blockers(&left, &first, &[]).await;
    sync(&left, &right, &mut link).await;
    assert!(blockers(&left).await.is_empty());
    assert!(blockers(&right).await.is_empty());

    // The two requests were independently permitted. Opposite edges have
    // different identities, so neither is silently discarded on merge.
    set_blockers(&left, &first, &[&second]).await;
    set_blockers(&right, &second, &[&first]).await;
    sync(&left, &right, &mut link).await;
    for board in [&left, &right] {
        let edges = blockers(board).await;
        assert_eq!(edges.len(), 2);
        assert!(has_edge(&edges, &first, &second));
        assert!(has_edge(&edges, &second, &first));
    }

    set_tag(&left, &first, "synchronized").await;
    sync(&left, &right, &mut link).await;
    let received = field(
        &right,
        "{worktrackerIssueLabels{nodes{issueId label{name}}}}",
        json!({}),
        "worktrackerIssueLabels",
    )
    .await;
    assert_eq!(received["nodes"].as_array().unwrap().len(), 1);
    assert!(same_uuid(&received["nodes"][0]["issueId"], &first));
    assert_eq!(received["nodes"][0]["label"]["name"], "synchronized");

    set_tag(&left, &first, "independent").await;
    set_tag(&right, &first, "independent").await;
    sync(&left, &right, &mut link).await;
    for board in [&left, &right] {
        let labels = field(
            board,
            "{worktrackerIssueLabels{nodes{id issueId label{name}}}}",
            json!({}),
            "worktrackerIssueLabels",
        )
        .await;
        let labels = labels["nodes"].as_array().unwrap();
        assert_eq!(labels.len(), 2);
        assert!(labels.iter().all(|row| same_uuid(&row["issueId"], &first)));
        assert!(labels
            .iter()
            .any(|row| row["label"]["name"] == "synchronized"));
        assert!(labels
            .iter()
            .any(|row| row["label"]["name"] == "independent"));
    }
}

#[tokio::test]
async fn workflow_edges_and_launch_bindings_keep_each_boards_numeric_ids() {
    let (left, _, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let from = state(&left, &project, "From").await;
    let to = state(&left, &project, "To").await;
    let spare = state(&left, &project, "Spare").await;
    let right = pair(&left).await;
    let mut link = BoardLink::new();

    let own_edge = add_transition(&left, &kind["id"], &from, &to).await;
    add_transition(&right, &kind["id"], &from, &spare).await;
    let own_binding = set_prompt(&left, &kind["id"], &to, "Shared prompt", true).await;
    set_prompt(&right, &kind["id"], &spare, "Independent prompt", false).await;
    sync(&left, &right, &mut link).await;

    let received_edge = find_transition(&right, &from, &to).await;
    assert_ne!(own_edge["id"], received_edge["id"]);
    assert_eq!(received_edge["agentAllowed"], true);
    let fetched = field(
        &right,
        "query($id:Int!){ worktrackerIssuetypetransition(filters:{id:{eq:$id}}){nodes{id agentAllowed}} }",
        json!({"id":received_edge["id"]}),
        "worktrackerIssuetypetransition",
    ).await;
    assert_eq!(fetched["nodes"][0]["id"], received_edge["id"]);

    let received_binding = find_prompt(&right, "Shared prompt").await;
    assert_ne!(own_binding["id"], received_binding["id"]);
    assert_eq!(received_binding["requiredSkills"], json!(["tdd"]));

    field(
        &left,
        "mutation($t:String!,$f:String!,$to:String!,$r:Int!){update_issue_type_transition(issue_type_id:$t,from_state_id:$f,to_state_id:$to,workflow_revision:$r,agent_allowed:false,handoff:false){id}}",
        json!({"t":kind["id"],"f":from,"to":to,"r":revision(&left, &kind["id"]).await}),
        "update_issue_type_transition",
    ).await;
    set_prompt(&left, &kind["id"], &to, "Edited shared prompt", false).await;
    sync(&left, &right, &mut link).await;
    let edited_edge = find_transition(&right, &from, &to).await;
    assert_eq!(edited_edge["id"], received_edge["id"]);
    assert_eq!(edited_edge["agentAllowed"], false);
    let edited_binding = find_prompt(&right, "Edited shared prompt").await;
    assert_eq!(edited_binding["id"], received_binding["id"]);
    assert_eq!(edited_binding["requiredSkills"], json!([]));
}

async fn pair(left: &BoardBackend) -> BoardBackend {
    let right = BoardBackend::joined_from(left, 4000).await;
    left.install_sync(&[&right]).await;
    right
}

pub(super) async fn task_type(board: &BoardBackend, project: &str) -> Value {
    field(
        board,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Relationship task",level:"task"}){id}}"#,
        json!({"p":project}),
        "worktrackerIssuetypeCreateOne",
    ).await
}

pub(super) async fn task(
    board: &BoardBackend,
    module: &str,
    project: &str,
    kind: &Value,
    name: &str,
) -> Value {
    field(
        board,
        "mutation($p:String!,$m:String!,$t:String!,$n:String!){create_work_item(project_id:$p,parent_id:$m,issue_type_id:$t,name:$n){id}}",
        json!({"p":project,"m":module,"t":kind,"n":name}),
        "create_work_item",
    ).await["id"].clone()
}

pub(super) async fn set_blockers(board: &BoardBackend, issue: &Value, blockers: &[&Value]) {
    field(
        board,
        "mutation($i:String!,$b:[String!]!){update_work_item(id:$i,blocked_by_ids:$b){id}}",
        json!({"i":issue,"b":blockers}),
        "update_work_item",
    )
    .await;
}

async fn set_tag(board: &BoardBackend, issue: &Value, tag: &str) {
    field(
        board,
        "mutation($i:String!,$tag:String!){update_work_item(id:$i,tag_names:[$tag]){id}}",
        json!({"i":issue,"tag":tag}),
        "update_work_item",
    )
    .await;
}

async fn blockers(board: &BoardBackend) -> Vec<Value> {
    field(
        board,
        "{worktrackerIssueBlockedBy{nodes{id fromIssueId toIssueId}}}",
        json!({}),
        "worktrackerIssueBlockedBy",
    )
    .await["nodes"]
        .as_array()
        .unwrap()
        .clone()
}

fn has_edge(edges: &[Value], from: &Value, to: &Value) -> bool {
    edges
        .iter()
        .any(|edge| same_uuid(&edge["fromIssueId"], from) && same_uuid(&edge["toIssueId"], to))
}

fn same_uuid(a: &Value, b: &Value) -> bool {
    uuid::Uuid::parse_str(a.as_str().unwrap()).unwrap()
        == uuid::Uuid::parse_str(b.as_str().unwrap()).unwrap()
}

pub(super) async fn state(board: &BoardBackend, project: &str, label: &str) -> Value {
    field(
        board,
        r##"mutation($p:String!,$name:String!){create_state(project_id:$p,name:$name,group:"unstarted",color:"#445566"){id}}"##,
        json!({"p":project,"name":label}),
        "create_state",
    ).await["id"].clone()
}

async fn revision(board: &BoardBackend, kind: &Value) -> Value {
    field(
        board,
        "query($t:String!){ worktrackerIssuetype(filters:{id:{eq:$t}}){nodes{workflowRevision}} }",
        json!({"t":kind}),
        "worktrackerIssuetype",
    )
    .await["nodes"][0]["workflowRevision"]
        .clone()
}

async fn add_transition(board: &BoardBackend, kind: &Value, from: &Value, to: &Value) -> Value {
    field(
        board,
        "mutation($t:String!,$f:String!,$to:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$f,to_state_id:$to,workflow_revision:$r,agent_allowed:true,handoff:false){id}}",
        json!({"t":kind,"f":from,"to":to,"r":revision(board, kind).await}),
        "create_issue_type_transition",
    ).await
}

async fn find_transition(board: &BoardBackend, from: &Value, to: &Value) -> Value {
    let rows = field(
        board,
        "{worktrackerIssuetypetransition{nodes{id fromStateId toStateId agentAllowed}}}",
        json!({}),
        "worktrackerIssuetypetransition",
    )
    .await;
    rows["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| same_uuid(&row["fromStateId"], from) && same_uuid(&row["toStateId"], to))
        .expect("transition with board endpoints")
        .clone()
}

async fn set_prompt(
    board: &BoardBackend,
    kind: &Value,
    state: &Value,
    prompt: &str,
    with_skills: bool,
) -> Value {
    field(
        board,
        "mutation($t:String!,$s:String!,$r:Int!,$p:String!,$skills:[String!]){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:$p,required_skills:$skills){id}}",
        json!({"t":kind,"s":state,"r":revision(board,kind).await,"p":prompt,"skills":if with_skills { vec!["tdd"] } else { Vec::new() }}),
        "upsert_issue_type_launch_binding",
    ).await
}

async fn find_prompt(board: &BoardBackend, prompt: &str) -> Value {
    field(
        board,
        "query($p:String!){worktrackerLaunchbinding(filters:{prompt:{eq:$p}}){nodes{id requiredSkills}}}",
        json!({"p":prompt}),
        "worktrackerLaunchbinding",
    ).await["nodes"][0].clone()
}

#[tokio::test]
async fn reasoning_pairs_capture_catalog_writes_outside_graphql() {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};

    let left = BoardBackend::start(1000).await;
    let catalog = field(
        &left,
        "{worktrackerAgentmodel {nodes {id}}}",
        json!({}),
        "worktrackerAgentmodel",
    )
    .await;
    let model = uuid::Uuid::parse_str(catalog["nodes"][0]["id"].as_str().unwrap())
        .unwrap()
        .simple()
        .to_string();
    let received_level = uuid::Uuid::new_v4().simple().to_string();
    let concurrent_level = uuid::Uuid::new_v4().simple().to_string();
    // The provider inventory has no public mutation for registering options.
    // Seed the options as the inventory would before cloning the baseline.
    left.database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO worktracker_reasoninglevel(id,name)
             VALUES (?, 'board-test-received'), (?, 'board-test-concurrent')",
            [
                received_level.as_str().into(),
                concurrent_level.as_str().into(),
            ],
        ))
        .await
        .unwrap();
    let right = pair(&left).await;

    assert_eq!(reasoning_links(&right, &received_level).await, json!([]));
    for (board, level) in [
        (&left, &received_level),
        (&left, &concurrent_level),
        (&right, &concurrent_level),
    ] {
        // The catalog installer writes this table outside the GraphQL seam.
        board.database().execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO worktracker_agentmodelreasoninglevel(agent_model_id,reasoning_level_id) VALUES (?,?)",
            [model.as_str().into(), level.as_str().into()],
        )).await.unwrap();
    }
    sync(&left, &right, &mut BoardLink::new()).await;
    for board in [&left, &right] {
        for level in [&received_level, &concurrent_level] {
            let rows = reasoning_links(board, level).await;
            assert_eq!(rows.as_array().unwrap().len(), 1);
            assert!(same_uuid(&rows[0]["agentModelId"], &json!(model)));
        }
    }
    assert_ne!(
        reasoning_links(&left, &received_level).await[0]["id"],
        reasoning_links(&right, &received_level).await[0]["id"],
    );
}

async fn reasoning_links(board: &BoardBackend, level: &str) -> Value {
    field(
        board,
        "query($level:String!){ worktrackerAgentmodelreasoninglevel(filters:{reasoningLevelId:{eq:$level}}){nodes{id agentModelId}} }",
        json!({"level":level}),
        "worktrackerAgentmodelreasoninglevel",
    ).await["nodes"].clone()
}

#[tokio::test]
async fn same_workflow_slots_created_offline_keep_their_local_numbers() {
    let (left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let from = state(&left, &project, "Apart source").await;
    let to = state(&left, &project, "Apart destination").await;
    let spare = state(&left, &project, "Apart spare").await;
    let right = pair(&left).await;
    let mut link = BoardLink::new();

    // Offset the row IDs before creating the same logical slots.
    add_transition(&right, &kind["id"], &from, &spare).await;
    set_prompt(&right, &kind["id"], &spare, "Spare binding", false).await;
    let edge_left = add_transition(&left, &kind["id"], &from, &to).await;
    let edge_right = add_transition(&right, &kind["id"], &from, &to).await;
    let binding_left = set_prompt(&left, &kind["id"], &to, "Earlier binding", false).await;
    let binding_right = set_prompt(&right, &kind["id"], &to, "Later binding", true).await;
    assert_ne!(edge_left["id"], edge_right["id"]);
    assert_ne!(binding_left["id"], binding_right["id"]);
    field(
        &right,
        "mutation($t:String!,$f:String!,$to:String!,$r:Int!){update_issue_type_transition(issue_type_id:$t,from_state_id:$f,to_state_id:$to,workflow_revision:$r,agent_allowed:false,handoff:false){id}}",
        json!({"t":kind["id"],"f":from,"to":to,"r":revision(&right,&kind["id"]).await}),
        "update_issue_type_transition",
    ).await;

    let create_type = r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Created apart",level:"task"}){id}}"#;
    let left_type = field(
        &left,
        create_type,
        json!({"p":project}),
        "worktrackerIssuetypeCreateOne",
    )
    .await;
    let right_type = field(
        &right,
        create_type,
        json!({"p":project}),
        "worktrackerIssuetypeCreateOne",
    )
    .await;
    assert_eq!(left_type["id"], right_type["id"]);
    let ticket = task(
        &left,
        &module,
        &project,
        &left_type["id"],
        "Depends on the new type",
    )
    .await;
    sync(&left, &right, &mut link).await;
    for (board, edge, binding) in [
        (&left, edge_left, binding_left),
        (&right, edge_right, binding_right),
    ] {
        let confirmed = find_transition(board, &from, &to).await;
        assert_eq!(confirmed["id"], edge["id"]);
        assert_eq!(confirmed["agentAllowed"], false);
        let confirmed = find_prompt(board, "Later binding").await;
        assert_eq!(confirmed["id"], binding["id"]);
        assert_eq!(confirmed["requiredSkills"], json!(["tdd"]));
        let installed = field(
            board,
            "query($i:String!){worktrackerIssue(filters:{id:{eq:$i}}){nodes{issueTypeId}}}",
            json!({"i":ticket}),
            "worktrackerIssue",
        )
        .await;
        assert!(same_uuid(
            &installed["nodes"][0]["issueTypeId"],
            &left_type["id"]
        ));
    }
}

#[tokio::test]
async fn concurrent_project_keys_keep_both_projects_and_their_tickets() {
    let (left, right, _, _) = super::pair().await;
    let mut owned = Vec::new();
    for (board, name) in [(&left, "Left project"), (&right, "Right project")] {
        let project = field(
            board,
            "mutation($n:String!){create_project(name:$n,slug:\"TIE\"){id}}",
            json!({"n":name}),
            "create_project",
        )
        .await;
        let kinds = field(
            board,
            "query($p:String!){worktrackerIssuetype(filters:{projectId:{eq:$p},level:{eq:\"module\"}}){nodes{id}}}",
            json!({"p":project["id"]}),
            "worktrackerIssuetype",
        )
        .await;
        let module = field(
            board,
            "mutation($p:String!,$t:String!){create_work_item(project_id:$p,issue_type_id:$t,name:\"Module made while apart\"){id sequenceId}}",
            json!({"p":project["id"],"t":kinds["nodes"][0]["id"]}),
            "create_work_item",
        )
        .await;
        owned.push((project["id"].clone(), module));
    }
    sync(&left, &right, &mut BoardLink::new()).await;
    let mut expected_slugs = None;
    for board in [&left, &right] {
        let mut slugs = Vec::new();
        for (project, module) in &owned {
            let projects = field(
                board,
                "query($p:String!){worktrackerProject(filters:{id:{eq:$p}}){nodes{slug}}}",
                json!({"p":project}),
                "worktrackerProject",
            )
            .await;
            slugs.push(projects["nodes"][0]["slug"].clone());
            let items = field(
                board,
                "query($i:String!){worktrackerIssue(filters:{id:{eq:$i}}){nodes{projectId sequenceId}}}",
                json!({"i":module["id"]}),
                "worktrackerIssue",
            )
            .await;
            assert!(same_uuid(&items["nodes"][0]["projectId"], project));
            assert_eq!(items["nodes"][0]["sequenceId"], module["sequenceId"]);
        }
        assert_ne!(slugs[0], slugs[1]);
        assert!(slugs.contains(&json!("TIE")));
        if let Some(expected) = &expected_slugs {
            assert_eq!(expected, &slugs);
        } else {
            expected_slugs = Some(slugs);
        }
    }
}

#[path = "relationships_workflow.rs"]
mod workflow;
