//! Two disposable boards, two clones and one bare remote for Move tests.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use serde_json::{json, Value};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_work_management::ModuleLinkStore;

use crate::{
    worktree::create::test_support::git, RepositoryLocks, WorkspaceOperationJournal,
    WorktreeChangesService, WorktreeCreateService, WorktreeDiscardService, WorktreeOperations,
};

use super::*;

pub(super) struct LocalPeer {
    pub(super) operations: WorktreeOperations,
    pub(super) reject_receive: AtomicBool,
    pub(super) lose_receipt: AtomicBool,
    pub(super) bound: std::sync::Mutex<Option<MoveCodeTransfer>>,
    /// What the source-side peer check refuses with, as a mid-turn sibling run does.
    pub(super) observe_refusal: std::sync::Mutex<Option<MoveCodeError>>,
}

#[async_trait]
impl MoveCodePeer for LocalPeer {
    async fn observe(&self, task_id: &str) -> Result<MoveDestination, MoveCodeError> {
        if let Some(refusal) = self.observe_refusal.lock().unwrap().clone() {
            return Err(refusal);
        }
        let bound = self.bound.lock().unwrap().clone();
        match bound {
            Some(transfer) => Ok(transfer.expected),
            None => self.operations.observe_move_worktree_code(task_id).await,
        }
    }

    async fn before_push(&self, transfer: &MoveCodeTransfer) -> Result<(), MoveCodeError> {
        let mut bound = self.bound.lock().unwrap();
        match bound.as_ref() {
            Some(saved) if saved != transfer => Err(MoveCodeError::SourceChanged),
            Some(_) => Ok(()),
            None => {
                *bound = Some(transfer.clone());
                Ok(())
            }
        }
    }

    async fn receive(&self, transfer: MoveCodeTransfer) -> Result<(), MoveCodeError> {
        assert_eq!(self.bound.lock().unwrap().as_ref(), Some(&transfer));
        if self.reject_receive.load(Ordering::SeqCst) {
            return Err(MoveCodeError::DestinationUnreachable);
        }
        self.operations
            .receive_verified_move_worktree_code(transfer)
            .await?;
        if self.lose_receipt.load(Ordering::SeqCst) {
            return Err(MoveCodeError::DestinationUnreachable);
        }
        Ok(())
    }
}

/// Serializes the process-wide checkout base across Move tests.
static CHECKOUT_BASE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) struct CheckoutBase {
    previous: Option<std::ffi::OsString>,
    _serialized: tokio::sync::MutexGuard<'static, ()>,
}

impl CheckoutBase {
    pub(super) async fn target(path: &Path) -> Self {
        let serialized = CHECKOUT_BASE_LOCK.lock().await;
        let key = "MUXED_WORKTREES_DIR";
        let previous = std::env::var_os(key);
        std::env::set_var(key, path);
        Self {
            previous,
            _serialized: serialized,
        }
    }
}

impl Drop for CheckoutBase {
    fn drop(&mut self) {
        if let Some(previous) = self.previous.as_ref() {
            std::env::set_var("MUXED_WORKTREES_DIR", previous);
        } else {
            std::env::remove_var("MUXED_WORKTREES_DIR");
        }
    }
}

async fn board(directory: &Path) -> (DatabaseConnection, TransportApiImpl) {
    std::fs::create_dir_all(directory).unwrap();
    let transport = TransportApiImpl::new();
    let runtime = adopt_worktracker_and_install(
        &directory.join("rust-core.sqlite3"),
        directory,
        &transport,
        InstallationOwnership::Owned,
    )
    .await
    .unwrap()
    .runtime;
    ticketry_settings::publish_readiness(
        directory,
        &ticketry_settings::Slice2Readiness::complete(),
    )
    .unwrap();
    ticketry_runs::publish_readiness(directory, &ticketry_runs::Slice3Readiness::complete())
        .unwrap();
    crate::publish_readiness(directory, &crate::Slice4Readiness::complete()).unwrap();
    (runtime.commands().clone(), transport)
}

async fn graphql(api: &TransportApiImpl, query: &str, variables: Value) -> Value {
    let request = json!({"query":query,"variables":variables});
    let response: Value =
        serde_json::from_str(&api.clone().graphql_execute(request.to_string()).await).unwrap();
    assert!(response["errors"].is_null(), "{response}");
    response["data"].clone()
}

async fn ticket(api: &TransportApiImpl) -> (String, String) {
    let catalogue = graphql(
        api,
        "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id name level}}}",
        json!({}),
    )
    .await;
    let project = &catalogue["worktrackerProject"]["nodes"][0]["id"];
    let kinds = catalogue["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap();
    let module_kind = &kinds.iter().find(|kind| kind["level"] == "module").unwrap()["id"];
    let task_kind = graphql(
        api,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Move task",level:"task"}){id}}"#,
        json!({"p":project}),
    ).await["worktrackerIssuetypeCreateOne"]["id"].clone();
    let module = graphql(
        api,
        r#"mutation($p:String!,$t:String!){
        create_work_item(project_id:$p,issue_type_id:$t,name:"Code move"){id}
    }"#,
        json!({"p":project,"t":module_kind}),
    )
    .await["create_work_item"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = graphql(
        api,
        r#"mutation($p:String!,$t:String!,$m:String!){
        create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:"Shared ticket"){id}
    }"#,
        json!({"p":project,"t":task_kind,"m":module}),
    )
    .await["create_work_item"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (module, task)
}

fn operations(database: DatabaseConnection) -> WorktreeOperations {
    let journal = WorkspaceOperationJournal::new(database.clone());
    let locks = RepositoryLocks::shared();
    let create = WorktreeCreateService::new(database.clone(), journal.clone(), None, locks.clone());
    let discard = WorktreeDiscardService::new(database, journal, None, locks);
    let changes = WorktreeChangesService::from_status(create.status_service().clone());
    WorktreeOperations::new(create, discard, changes)
}

fn local_git_pair(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let origin = root.join("remote.git");
    let source = root.join("source-repo");
    let destination = root.join("destination-repo");
    git(&["init", "--bare", origin.to_str().unwrap()], root);
    std::fs::create_dir_all(&source).unwrap();
    git(&["init", "-b", "main"], &source);
    git(&["config", "core.hooksPath", "/dev/null"], &source);
    git(&["config", "user.name", "Ticketry Test"], &source);
    git(&["config", "user.email", "test@ticketry.invalid"], &source);
    std::fs::write(source.join("README.md"), "base\n").unwrap();
    std::fs::write(source.join(".gitignore"), ".env\n").unwrap();
    git(&["add", "--all"], &source);
    git(&["commit", "-m", "ignore local environment"], &source);
    git(
        &["remote", "add", "origin", origin.to_str().unwrap()],
        &source,
    );
    git(&["push", "origin", "main"], &source);
    git(
        &[
            "clone",
            "--branch",
            "main",
            origin.to_str().unwrap(),
            destination.to_str().unwrap(),
        ],
        root,
    );
    git(&["config", "user.name", "Ticketry Test"], &destination);
    git(
        &["config", "user.email", "test@ticketry.invalid"],
        &destination,
    );
    git(&["config", "core.hooksPath", "/dev/null"], &destination);
    (origin, source, destination)
}

/// A source Mac with the ticket's worktree and a destination Mac with the
/// Module folder only, both cloned from one bare remote.
pub(super) struct MoveFixture {
    pub(super) origin: PathBuf,
    pub(super) source_repository: PathBuf,
    pub(super) task_id: String,
    pub(super) source: WorktreeOperations,
    pub(super) peer: LocalPeer,
    pub(super) source_path: PathBuf,
    pub(super) branch: String,
    // Dropped last, after every service above releases its files.
    _checkout_base: CheckoutBase,
    pub(super) root: tempfile::TempDir,
}

impl MoveFixture {
    pub(super) async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let checkout_base = CheckoutBase::target(&root.path().join("worktrees")).await;
        let (origin, source_repository, destination_repository) = local_git_pair(root.path());
        let source_store = root.path().join("source-board");
        let destination_store = root.path().join("destination-board");
        let (source_db, source_api) = board(&source_store).await;
        let (module_id, task_id) = ticket(&source_api).await;
        std::fs::create_dir(&destination_store).unwrap();
        source_db
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "VACUUM INTO ?",
                [destination_store.join("state.db").to_str().unwrap().into()],
            ))
            .await
            .unwrap();
        let (destination_db, _) = board(&destination_store).await;
        for (db, repo) in [
            (&source_db, &source_repository),
            (&destination_db, &destination_repository),
        ] {
            ModuleLinkStore::new(db.clone())
                .set(&module_id, repo.to_str().unwrap())
                .await
                .unwrap();
        }
        let source = operations(source_db);
        let peer = LocalPeer {
            operations: operations(destination_db),
            reject_receive: AtomicBool::new(false),
            lose_receipt: AtomicBool::new(false),
            bound: Default::default(),
            observe_refusal: Default::default(),
        };
        let source_status = source
            .create()
            .create(&task_id, &uuid::Uuid::new_v4().to_string())
            .await
            .unwrap();
        let source_path = PathBuf::from(source_status.path.unwrap());
        let branch = source_status.branch.unwrap();
        Self {
            origin,
            source_repository,
            task_id,
            source,
            peer,
            source_path,
            branch,
            _checkout_base: checkout_base,
            root,
        }
    }

    /// The ticket branch on the bare remote, if Move has pushed it.
    pub(super) fn remote_branch(&self) -> Option<String> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.origin)
            .args(["rev-parse", "--verify", "--quiet", &self.branch])
            .output()
            .unwrap();
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}
