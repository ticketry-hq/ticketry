//! A real Ticketry board in a temporary directory, reached through the phone
//! link. Only the chat host is a fake, and it is not running until a test
//! installs it.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri_graphql::TransportApiImpl;
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{
    adopt_worktracker_and_install, AdoptedWorktracker, InstallationOwnership,
};
use ticketry_phone_link::PhoneLinkHost;
use ticketry_terminal::TerminalCleanupService;
use ticketry_work_management::AttachmentStorage;

use super::chat_fake::FakeChat;
use super::link_fixture::{Link, Phone};

pub struct RealBoard {
    pub link: Link,
    pub chat: Arc<FakeChat>,
    pub folder: tempfile::TempDir,
    /// Where the board keeps its database and attachments.
    pub board: tempfile::TempDir,
    adopted: AdoptedWorktracker,
    _owned: DataDirectoryGuard,
}

impl RealBoard {
    pub async fn open() -> Self {
        let board = tempfile::tempdir().unwrap();
        let owned = DataDirectoryGuard::acquire(board.path()).unwrap();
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
                documents: adopted.runtime.documents().clone(),
                attachments: AttachmentStorage::new(board.path().join("media")),
                database,
            },
            chat.clone(),
        )
        .await;
        Self {
            link,
            chat,
            folder: tempfile::tempdir().unwrap(),
            adopted,
            _owned: owned,
            board,
        }
    }

    pub fn database(&self) -> &sea_orm::DatabaseConnection {
        self.adopted.runtime.commands()
    }

    pub fn start_chat_host(&self) {
        self.adopted
            .runtime
            .chat_host_slot()
            .install(self.chat.clone());
    }
}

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

/// One field of a call that must succeed.
pub async fn field(phone: &Phone<'_>, name: &str, query: &str, variables: Value) -> Value {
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

const CREATE_WORK_ITEM: &str = "mutation($p:String!,$t:String!,$n:String!,$m:String){create_work_item(project_id:$p,issue_type_id:$t,name:$n,parent_id:$m){id}}";

pub struct Module {
    pub project: String,
    pub id: String,
}

/// A module on a Git checkout with Codex and Claude turned on, all made
/// through the phone link itself.
pub async fn module(phone: &Phone<'_>, folder: &Path) -> Module {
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
    let module = field(
        phone,
        "create_work_item",
        CREATE_WORK_ITEM,
        json!({"p":project,"t":module_kind,"n":"Sample module"}),
    )
    .await["id"]
        .clone();
    field(
        phone,
        "set_module_link",
        "mutation($m:String!,$f:String!){set_module_link(module_id:$m,link:{path:$f}){path}}",
        json!({"m":module,"f":folder.to_str().unwrap()}),
    )
    .await;
    field(phone, "update_provider_catalog", r#"mutation{update_provider_catalog(activated_providers:["codex","claude"],codex_profiles:[],default_provider:"codex"){global_default{provider}}}"#, json!({})).await;
    Module {
        project: project.as_str().unwrap().to_owned(),
        id: module.as_str().unwrap().to_owned(),
    }
}

/// One ticket in `module` whose stage runs Codex.
pub async fn ticket(phone: &Phone<'_>, module: &Module) -> String {
    let project = &module.project;
    let state = field(phone, "create_state", r#"mutation($p:String!){create_state(project_id:$p,name:"Phone queue",group:"unstarted"){id}}"#, json!({"p":project})).await["id"].clone();
    let kind = field(phone, "worktrackerIssuetypeCreateOne", r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Phone task",level:"task"}){id}}"#, json!({"p":project})).await["id"].clone();
    let revision = |kind: Value| async move {
        field(phone, "worktrackerIssuetype", "query($t:String!){worktrackerIssuetype(filters:{id:{eq:$t}}){nodes{workflowRevision}}}", json!({"t":kind})).await["nodes"][0]["workflowRevision"].clone()
    };
    field(phone, "update_issue_type", "mutation($t:String!,$s:String!,$r:Int!){update_issue_type(id:$t,start_state_id:$s,workflow_revision:$r){id}}", json!({"t":kind,"s":state,"r":revision(kind.clone()).await})).await;
    field(phone, "upsert_issue_type_launch_binding", r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Do this ticket.",auto_start:false){autoStart}}"#, json!({"t":kind,"s":state,"r":revision(kind.clone()).await})).await;
    field(
        phone,
        "create_work_item",
        CREATE_WORK_ITEM,
        json!({"p":project,"t":kind,"n":"Sample ticket","m":module.id}),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned()
}
