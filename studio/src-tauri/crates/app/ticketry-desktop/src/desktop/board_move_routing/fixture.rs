//! Two product boards that share one ticket, its module and one bare git
//! remote. The desk Mac runs the original chat in the ticket's worktree; the
//! laptop has the Module folder only. Both are joined, enrolled and synced.

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::future::try_join;
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::{AttachedHost, AttachedHostConfig, ChatHostStatus};
use ticketry_launch::{ChatHostSlot, TerminalLaunchError};
use ticketry_settings::{assign_board_person, BoardActor, BoardPersonChoice};
use ticketry_terminal::{
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};
use ticketry_workspace_runtime::{
    RepositoryLocks, WorkspaceOperationJournal, WorktreeChangesService, WorktreeCreateService,
    WorktreeDiscardService, WorktreeOperations,
};

use super::board_backend::{BoardBackend, BoardLink};
use super::fake_t3::{FakeChatHost, FakeT3, MacSide};
use super::fake_t3_code::FakeT3Code;

/// Serializes the process-wide checkout base across Move routing tests.
static CHECKOUT_BASE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct NoTerminal;

#[async_trait::async_trait]
impl TerminalLaunchRuntime for NoTerminal {
    async fn observe(&self, _agent_run_id: &str) -> TerminalRuntimeObservation {
        TerminalRuntimeObservation::Missing
    }

    async fn materialize_and_create(
        &self,
        _material: &ticketry_entities::launch_material::Model,
        _checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        unreachable!("a Move starts a chat, never a terminal")
    }
}

pub(super) struct Mac {
    pub(super) board: BoardBackend,
    pub(super) actor: BoardActor,
    pub(super) side: MacSide,
    pub(super) chat: Arc<FakeChatHost>,
}

impl Mac {
    pub(super) fn starts(&self) -> usize {
        self.chat.starts.lock().unwrap().len()
    }

    pub(super) async fn seed_chat(
        &self,
        task: &str,
        thread: &str,
        checkout: &Path,
        workflow_chat: bool,
    ) -> String {
        let run_id = uuid::Uuid::new_v4().simple().to_string();
        self.board
            .database()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO agent_runs (id, issue_id, status, started_at, scope, host, t3_environment_id, t3_thread_id, workflow_chat, cwd)
                 VALUES (?, ?, 'running', CURRENT_TIMESTAMP, 'task', 't3_thread', ?, ?, ?, ?)",
                [
                    run_id.as_str().into(),
                    task.replace('-', "").into(),
                    self.side.environment.as_str().into(),
                    thread.into(),
                    workflow_chat.into(),
                    checkout.to_str().unwrap().into(),
                ],
            ))
            .await
            .unwrap();
        run_id
    }

    pub(super) async fn accept_launches(&self, enabled: bool) {
        field(
            &self.board,
            "mutation($e:Boolean!){update_remote_launch_setting(enabled:$e){value}}",
            json!({"e": enabled}),
            "update_remote_launch_setting",
        )
        .await;
    }
}

pub(super) struct MovePair {
    pub(super) desk: Mac,
    pub(super) laptop: Mac,
    pub(super) links: Arc<FakeT3>,
    pub(super) task: String,
    pub(super) source_run: String,
    pub(super) source_thread: String,
    pub(super) source_checkout: PathBuf,
    pub(super) branch: String,
    previous_base: Option<std::ffi::OsString>,
    _serialized: tokio::sync::MutexGuard<'static, ()>,
    _root: tempfile::TempDir,
}

impl Drop for MovePair {
    fn drop(&mut self) {
        match self.previous_base.take() {
            Some(previous) => std::env::set_var("MUXED_WORKTREES_DIR", previous),
            None => std::env::remove_var("MUXED_WORKTREES_DIR"),
        }
    }
}

impl MovePair {
    pub(super) async fn start(workflow_chat: bool) -> Self {
        Self::start_with_servers(workflow_chat, None).await
    }

    pub(super) async fn start_with_servers(
        workflow_chat: bool,
        servers: Option<(&FakeT3Code, &FakeT3Code)>,
    ) -> Self {
        let serialized = CHECKOUT_BASE.lock().await;
        let root = tempfile::tempdir().unwrap();
        let previous_base = std::env::var_os("MUXED_WORKTREES_DIR");
        std::env::set_var("MUXED_WORKTREES_DIR", root.path().join("worktrees"));
        let (desk_repository, laptop_repository) = repositories(root.path());

        let desk_board = BoardBackend::start(2_000).await;
        let (module, task) = ticket(&desk_board).await;
        let laptop_board = BoardBackend::joined_from(&desk_board, 1_000).await;
        for (board, folder) in [
            (&desk_board, &desk_repository),
            (&laptop_board, &laptop_repository),
        ] {
            field(
                board,
                "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
                json!({"m": module, "path": folder.to_str().unwrap()}),
                "set_module_link",
            )
            .await;
            field(
                board,
                r#"mutation {update_provider_catalog(activated_providers:["codex"],codex_profiles:[],default_provider:"codex"){global_default{provider}}}"#,
                json!({}),
                "update_provider_catalog",
            )
            .await;
        }
        desk_board.install_sync(&[&laptop_board]).await;
        let desk_actor = assign_board_person(
            desk_board.database(),
            "Desk",
            BoardPersonChoice::new_person("Asha"),
        )
        .await
        .unwrap();
        let laptop_actor = assign_board_person(
            laptop_board.database(),
            "Laptop",
            BoardPersonChoice::new_person("Jo"),
        )
        .await
        .unwrap();
        for board in [&desk_board, &laptop_board] {
            ticketry_runs::install_board_run_presence(board.database())
                .await
                .unwrap();
            ticketry_runs::install_board_peer_launch_consent(board.database())
                .await
                .unwrap();
        }

        let links = Arc::new(FakeT3::new(servers.is_some()));
        let desk = mac(
            root.path(),
            desk_board,
            desk_actor,
            "desk",
            servers.map(|(desk, _)| desk),
        )
        .await;
        let laptop = mac(
            root.path(),
            laptop_board,
            laptop_actor,
            "laptop",
            servers.map(|(_, laptop)| laptop),
        )
        .await;
        for (local, peer) in [(&desk, &laptop), (&laptop, &desk)] {
            EstablishedPair::new(
                local.actor.mac_id.clone(),
                peer.actor.mac_id.clone(),
                [7; 32].into(),
            )
            .unwrap()
            .store(&local.side.data_directory, &peer.side.environment)
            .unwrap();
            reachable(local, &peer.actor.mac_id).await;
            links.add(local.side.clone());
        }

        let created = desk
            .side
            .worktrees
            .create()
            .create(&task, &uuid::Uuid::new_v4().to_string())
            .await
            .unwrap();
        let source_checkout = PathBuf::from(created.path.unwrap());
        let branch = created.branch.unwrap();
        let source_thread = "original-thread".to_owned();
        let source_run = desk
            .seed_chat(&task, &source_thread, &source_checkout, workflow_chat)
            .await;
        let pair = Self {
            desk,
            laptop,
            links,
            task,
            source_run,
            source_thread,
            source_checkout,
            branch,
            previous_base,
            _serialized: serialized,
            _root: root,
        };
        pair.publish_workspaces().await;
        pair
    }

    /// The shared bare remote both Macs push to and fetch from.
    pub(super) fn origin(&self) -> PathBuf {
        self._root.path().join("remote.git")
    }

    /// Publish both Macs' workspace facts, then sync them.
    pub(super) async fn publish_workspaces(&self) {
        for mac in [&self.desk, &self.laptop] {
            ticketry_workspace_runtime::refresh_workspace_presence(mac.board.database())
                .await
                .unwrap();
        }
        self.sync().await;
    }

    /// One bounded Board sync exchange between the two Macs.
    pub(super) async fn sync(&self) {
        let (left, right) = (&self.desk.board, &self.laptop.board);
        let mut link = BoardLink::new();
        let (mut left_stream, mut right_stream) = link.restore();
        let (left_events, right_events) = (left.events(), right.events());
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            try_join(
                ticketry_board_sync::synchronize(
                    left.database(),
                    &left_events,
                    right.mac_id(),
                    &mut left_stream,
                ),
                ticketry_board_sync::synchronize(
                    right.database(),
                    &right_events,
                    left.mac_id(),
                    &mut right_stream,
                ),
            )
            .await
            .unwrap();
        })
        .await
        .expect("both boards finish a bounded sync exchange");
        link.cut().await;
    }

    /// A run of this ticket on `mac`, as the Board records it.
    pub(super) async fn run(
        &self,
        mac: &Mac,
        run_id: &str,
    ) -> Option<ticketry_entities::agent_run::Model> {
        use sea_orm::EntityTrait;
        ticketry_entities::agent_run::Entity::find_by_id(run_id)
            .one(mac.board.database())
            .await
            .unwrap()
    }
}

async fn mac(
    root: &Path,
    board: BoardBackend,
    actor: BoardActor,
    name: &str,
    server: Option<&FakeT3Code>,
) -> Mac {
    assert_eq!(actor.mac_id, board.mac_id());
    let database = board.database().clone();
    let environment = format!("{name}-t3");
    let chat = Arc::new(FakeChatHost {
        database: database.clone(),
        environment: environment.clone(),
        starts: Mutex::new(Vec::new()),
    });
    let slot = ChatHostSlot::new();
    slot.install(chat.clone());
    let terminal_launch =
        TerminalLaunchService::new(database.clone(), Arc::new(NoTerminal)).with_chat_host(slot);
    let config = AttachedHostConfig::new(root.join(format!("{name}-t3-host")), None, 1..=0);
    let host = match server {
        Some(server) => attach(config, server, &environment).await,
        None => AttachedHost::start(config),
    };
    let side = MacSide {
        data_directory: board.data_directory().to_owned(),
        mac_id: actor.mac_id.clone(),
        environment,
        terminal_launch,
        host,
        worktrees: operations(database.clone()),
        database,
    };
    Mac {
        board,
        actor,
        side,
        chat,
    }
}

async fn attach(
    config: AttachedHostConfig,
    server: &FakeT3Code,
    environment: &str,
) -> Arc<AttachedHost> {
    assert_eq!(server.environment_id(), environment);
    let link = format!(
        "http://127.0.0.1:{}/pair#token={}",
        server.port(),
        server.pairing_code()
    );
    let sign_in = ticketry_chat_host::connect(&link, |found| async move {
        assert_eq!(found, environment);
        Ok(())
    })
    .await
    .expect("sign in to fake T3 Code");
    sign_in
        .save(&config.data_dir)
        .expect("save fake T3 sign-in");
    let host = AttachedHost::start_for(config, environment.to_owned());
    let mut status = host.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(15),
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("the fake T3 environment becomes ready")
    .expect("the attached host keeps polling");
    host
}

fn operations(database: sea_orm::DatabaseConnection) -> WorktreeOperations {
    let journal = WorkspaceOperationJournal::new(database.clone());
    let locks = RepositoryLocks::shared();
    let create = WorktreeCreateService::new(database.clone(), journal.clone(), None, locks.clone());
    let discard = WorktreeDiscardService::new(database, journal, None, locks);
    let changes = WorktreeChangesService::from_status(create.status_service().clone());
    WorktreeOperations::new(create, discard, changes)
}

/// The other Mac is reachable over the sync link.
async fn reachable(local: &Mac, peer: &str) {
    local
        .board
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR REPLACE INTO board_run_reachability (board_mac_id, reachable, accepts_remote_launches)
             VALUES (?, 1, 1)",
            [peer.into()],
        ))
        .await
        .unwrap();
}

async fn ticket(board: &BoardBackend) -> (String, String) {
    let catalogue = field(
        board,
        "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id level}}}",
        json!({}),
        "worktrackerProject",
    )
    .await;
    let kinds = board
        .graphql("{worktrackerIssuetype{nodes{id level}}}", json!({}))
        .await;
    let project = catalogue["nodes"][0]["id"].as_str().unwrap().to_owned();
    let module_kind = kinds["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|kind| kind["level"] == "module")
        .unwrap()["id"]
        .clone();
    let task_kind = field(
        board,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Move task",level:"task"}){id}}"#,
        json!({"p": project}),
        "worktrackerIssuetypeCreateOne",
    )
    .await["id"]
        .clone();
    let create = "mutation($p:String!,$t:String!,$m:String,$n:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:$n){id}}";
    let module = field(
        board,
        create,
        json!({"p": project, "t": module_kind, "m": null, "n": "Code move"}),
        "create_work_item",
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = field(
        board,
        create,
        json!({"p": project, "t": task_kind, "m": module, "n": "Shared ticket"}),
        "create_work_item",
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // The ticket's type launches a chat in its current state, as a person's
    // Workflow would; auto-start stays off so nothing else launches.
    let state = field(
        board,
        "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{state{id}}}}",
        json!({"id": task}),
        "worktrackerIssue",
    )
    .await["nodes"][0]["state"]["id"]
        .clone();
    let revision = field(
        board,
        "query($id:String!){worktrackerIssuetype(filters:{id:{eq:$id}}){nodes{workflowRevision}}}",
        json!({"id": task_kind}),
        "worktrackerIssuetype",
    )
    .await["nodes"][0]["workflowRevision"]
        .clone();
    field(
        board,
        r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Continue this ticket.",auto_start:false){autoStart}}"#,
        json!({"t": task_kind, "s": state, "r": revision}),
        "upsert_issue_type_launch_binding",
    )
    .await;
    (module, task)
}

pub(super) async fn field(
    board: &BoardBackend,
    query: &str,
    variables: Value,
    name: &str,
) -> Value {
    let response = board.graphql(query, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"][name].clone()
}

/// A desk clone and a laptop clone of one bare remote. `.env` is ignored.
fn repositories(root: &Path) -> (PathBuf, PathBuf) {
    let origin = root.join("remote.git");
    let desk = root.join("desk-repo");
    let laptop = root.join("laptop-repo");
    git(root, &["init", "--bare", origin.to_str().unwrap()]);
    std::fs::create_dir_all(&desk).unwrap();
    git(&desk, &["init", "-b", "main"]);
    for repository in [&desk] {
        configure(repository);
    }
    std::fs::write(desk.join("README.md"), "base\n").unwrap();
    std::fs::write(desk.join(".gitignore"), ".env\n").unwrap();
    git(&desk, &["add", "--all"]);
    git(&desk, &["commit", "-m", "ignore local environment"]);
    git(
        &desk,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&desk, &["push", "origin", "main"]);
    git(
        root,
        &[
            "clone",
            "--branch",
            "main",
            origin.to_str().unwrap(),
            laptop.to_str().unwrap(),
        ],
    );
    configure(&laptop);
    (desk, laptop)
}

fn configure(repository: &Path) {
    git(repository, &["config", "core.hooksPath", "/dev/null"]);
    git(repository, &["config", "user.name", "Ticketry Test"]);
    git(
        repository,
        &["config", "user.email", "test@ticketry.invalid"],
    );
}

pub(super) fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(folder)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}
