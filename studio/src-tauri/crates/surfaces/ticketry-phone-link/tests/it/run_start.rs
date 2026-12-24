//! Starting an agent from a phone, on a real Ticketry board in a temporary
//! directory. Only the chat host is a fake.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri_graphql::TransportApiImpl;
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_phone_link::PhoneLinkHost;
use ticketry_terminal::TerminalCleanupService;

use super::chat_fake::FakeChat;
use super::link_fixture::{Link, Phone};

fn git(folder: &Path, arguments: &[&str]) {
    let done = Command::new("git")
        .current_dir(folder)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

async fn field(phone: &Phone<'_>, name: &str, query: &str, variables: Value) -> Value {
    let answer = phone.graphql(query, variables).await;
    assert!(answer["errors"].is_null(), "{answer}");
    answer["data"][name].clone()
}

/// What Ticketry publishes once it has finished starting.
fn open_every_gate(board: &Path) {
    ticketry_settings::publish_readiness(board, &ticketry_settings::Slice2Readiness::complete())
        .unwrap();
    ticketry_runs::publish_readiness(board, &ticketry_runs::Slice3Readiness::complete()).unwrap();
    ticketry_workspace_runtime::publish_readiness(
        board,
        &ticketry_workspace_runtime::Slice4Readiness::complete(),
    )
    .unwrap();
}

/// A module on a Git checkout and one ticket whose stage runs Codex, all
/// made through the phone link itself.
async fn ticket(phone: &Phone<'_>, folder: &Path) -> String {
    git(folder, &["init", "-q", "-b", "main"]);
    git(folder, &["commit", "-q", "--allow-empty", "-m", "Seed"]);
    let project = field(
        phone,
        "worktrackerProject",
        "{ worktrackerProject { nodes { id } } }",
        json!({}),
    )
    .await["nodes"][0]["id"]
        .clone();
    let kinds = field(
        phone,
        "worktrackerIssuetype",
        "{ worktrackerIssuetype { nodes { id level } } }",
        json!({}),
    )
    .await;
    let module_kind = kinds["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|kind| kind["level"] == "module")
        .unwrap()["id"]
        .clone();
    let create = "mutation($p:String!,$t:String!,$n:String!,$m:String){create_work_item(project_id:$p,issue_type_id:$t,name:$n,parent_id:$m){id}}";
    let module = field(
        phone,
        "create_work_item",
        create,
        json!({"p":project,"t":module_kind,"n":"Sample module"}),
    )
    .await["id"]
        .clone();
    let state = field(phone, "create_state", r#"mutation($p:String!){create_state(project_id:$p,name:"Phone queue",group:"unstarted"){id}}"#, json!({"p":project})).await["id"].clone();
    let kind = field(phone, "worktrackerIssuetypeCreateOne", r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Phone task",level:"task"}){id}}"#, json!({"p":project})).await["id"].clone();
    let revision = |kind: Value| async move {
        field(phone, "worktrackerIssuetype", "query($t:String!){worktrackerIssuetype(filters:{id:{eq:$t}}){nodes{workflowRevision}}}", json!({"t":kind})).await["nodes"][0]["workflowRevision"].clone()
    };
    field(phone, "update_issue_type", "mutation($t:String!,$s:String!,$r:Int!){update_issue_type(id:$t,start_state_id:$s,workflow_revision:$r){id}}", json!({"t":kind,"s":state,"r":revision(kind.clone()).await})).await;
    field(phone, "upsert_issue_type_launch_binding", r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Do this ticket.",auto_start:false){autoStart}}"#, json!({"t":kind,"s":state,"r":revision(kind.clone()).await})).await;
    field(
        phone,
        "set_module_link",
        "mutation($m:String!,$f:String!){set_module_link(module_id:$m,link:{path:$f}){path}}",
        json!({"m":module,"f":folder.to_str().unwrap()}),
    )
    .await;
    field(phone, "update_provider_catalog", r#"mutation{update_provider_catalog(activated_providers:["codex","claude"],codex_profiles:[],default_provider:"codex"){global_default{provider}}}"#, json!({})).await;
    field(
        phone,
        "create_work_item",
        create,
        json!({"p":project,"t":kind,"n":"Sample ticket","m":module}),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn one_request_id_starts_one_chat_however_often_it_is_sent() {
    let board = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let _owned = DataDirectoryGuard::acquire(board.path()).unwrap();
    let api = TransportApiImpl::new();
    let adopted = adopt_worktracker_and_install(
        &board.path().join("rust-core.sqlite3"),
        board.path(),
        &api,
        InstallationOwnership::Owned,
    )
    .await
    .map_err(|error| error.message)
    .unwrap();
    open_every_gate(board.path());
    let database = adopted.runtime.commands().clone();
    let chat = Arc::new(FakeChat::default());
    let link = Link::with(
        PhoneLinkHost {
            api,
            terminal_launch: adopted.runtime.terminal_launch_service(),
            cleanup: TerminalCleanupService::with_tmux(database.clone()),
            database,
        },
        chat.clone(),
    )
    .await;
    let phone = link.paired().await;
    let ticket = ticket(&phone, folder.path()).await;
    let start = |request: &str, provider: Option<&str>| {
        let body = json!({ "requestId": request, "issueId": ticket, "provider": provider });
        phone.post("/runs/start", body)
    };

    // Chat is not running yet: refused, and the same request can try again.
    let (status, refused) = start("ask-1", None).await;
    assert_eq!(
        (status, &refused["code"]),
        (503, &json!("chat_host_unavailable"))
    );
    adopted.runtime.chat_host_slot().install(chat.clone());

    let (status, first) = start("ask-1", None).await;
    assert_eq!(status, 200, "{first}");
    let run = first["agentRunId"].as_str().unwrap();
    assert_eq!(start("ask-1", None).await, (200, first.clone()));
    let started = |at: usize| chat.starts.lock().unwrap()[at].clone();
    assert_eq!(chat.starts.lock().unwrap().len(), 1, "one chat");
    assert_eq!(
        (
            started(0).agent_run_id.as_str(),
            started(0).provider.as_str()
        ),
        (run, "codex")
    );

    let (status, other) = start("ask-2", Some("claude")).await;
    assert_eq!(status, 200, "{other}");
    assert_ne!(other["agentRunId"], first["agentRunId"]);
    assert_eq!(started(1).provider, "claude");

    // The same request may not mean something else.
    let (status, refused) = start("ask-1", Some("claude")).await;
    assert_eq!(
        (status, &refused["code"]),
        (422, &json!("request_identity_conflict"))
    );
    let (status, refused) = phone
        .post(
            "/runs/start",
            json!({ "requestId": "ask-3", "issueId": "no-such-ticket" }),
        )
        .await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(chat.starts.lock().unwrap().len(), 2);
}
