use std::path::{Path, PathBuf};

use sea_orm::DatabaseConnection;
use serde_json::{json, Value};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_work_management::ModuleLinkStore;

use crate::{
    worktree::create::test_support::{git, repository},
    RepositoryLocks, WorkspaceOperationJournal, WorktreeChangesService, WorktreeCreateService,
    WorktreeDiscardService, WorktreeOperations,
};

pub(super) struct Fixture {
    directory: tempfile::TempDir,
    pub db: DatabaseConnection,
    pub journal: WorkspaceOperationJournal,
    pub operations: WorktreeOperations,
    pub repository: PathBuf,
    pub module: String,
    pub task: String,
    pub sibling: String,
    pub child: String,
}

impl Fixture {
    pub async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let api = TransportApiImpl::new();
        let runtime = adopt_worktracker_and_install(
            &directory.path().join("rust-core.sqlite3"),
            directory.path(),
            &api,
            InstallationOwnership::Owned,
        )
        .await
        .unwrap()
        .runtime;
        ticketry_settings::publish_readiness(
            directory.path(),
            &ticketry_settings::Slice2Readiness::complete(),
        )
        .unwrap();
        ticketry_runs::publish_readiness(
            directory.path(),
            &ticketry_runs::Slice3Readiness::complete(),
        )
        .unwrap();
        crate::publish_readiness(directory.path(), &crate::Slice4Readiness::complete()).unwrap();
        let catalog = graphql(
            &api,
            "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id level}}}",
            json!({}),
        )
        .await;
        let project = &catalog["worktrackerProject"]["nodes"][0]["id"];
        let kinds = catalog["worktrackerIssuetype"]["nodes"].as_array().unwrap();
        let module_kind = &kinds.iter().find(|kind| kind["level"] == "module").unwrap()["id"];
        let task_kind = graphql(
            &api,
            r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Adoption task",level:"task"}){id}}"#,
            json!({"p": project}),
        ).await["worktrackerIssuetypeCreateOne"]["id"].clone();
        let module = item(&api, project, module_kind, None, "Module").await;
        let task = item(&api, project, &task_kind, Some(&module), "Ticket").await;
        let sibling = item(&api, project, &task_kind, Some(&module), "Sibling").await;
        let child = item(&api, project, &task_kind, Some(&task), "Child").await;
        let repo = directory.path().join("module");
        repository(&repo);
        let db = runtime.commands().clone();
        ModuleLinkStore::new(db.clone())
            .set(&module, repo.to_str().unwrap())
            .await
            .unwrap();
        let journal = WorkspaceOperationJournal::new(db.clone());
        // The installed runtime's operations come from the dev-dependency
        // copy of this crate, a distinct type in unit tests; build this
        // crate's own over the same database instead.
        let operations = operations(db.clone(), journal.clone());
        Self {
            directory,
            db,
            journal,
            operations,
            repository: repo,
            module,
            task,
            sibling,
            child,
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    pub fn checkout(&self, name: &str) -> PathBuf {
        let checkout = self.path(name);
        add_checkout(&self.repository, &checkout, &["-b", &format!("t3/{name}")]);
        checkout.canonicalize().unwrap()
    }
}

fn operations(db: DatabaseConnection, journal: WorkspaceOperationJournal) -> WorktreeOperations {
    // Adoption publishes its facts through the runs outbox, as the
    // installed runtime does once the outbox is adopted.
    let events = Some(
        ticketry_runs::RunsServices::new(db.clone())
            .outbox()
            .events()
            .clone(),
    );
    let locks = RepositoryLocks::shared();
    let create =
        WorktreeCreateService::new(db.clone(), journal.clone(), events.clone(), locks.clone());
    let discard = WorktreeDiscardService::new(db, journal, events, locks);
    let changes = WorktreeChangesService::from_status(create.status_service().clone());
    WorktreeOperations::new(create, discard, changes)
}

pub(super) fn add_checkout(repository: &Path, checkout: &Path, options: &[&str]) {
    let mut args = vec!["worktree", "add", "-q"];
    args.extend(options);
    args.push(checkout.to_str().unwrap());
    git(&args, repository);
}

async fn item(
    api: &TransportApiImpl,
    project: &Value,
    kind: &Value,
    parent: Option<&str>,
    name: &str,
) -> String {
    graphql(
        api,
        r#"mutation($p:String!,$t:String!,$parent:String,$name:String!){
            create_work_item(project_id:$p,issue_type_id:$t,parent_id:$parent,name:$name){id}
        }"#,
        json!({"p": project, "t": kind, "parent": parent, "name": name}),
    )
    .await["create_work_item"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn graphql(api: &TransportApiImpl, query: &str, variables: Value) -> Value {
    let request = json!({"query": query, "variables": variables});
    let response: Value =
        serde_json::from_str(&api.clone().graphql_execute(request.to_string()).await).unwrap();
    assert!(response["errors"].is_null(), "{response}");
    response["data"].clone()
}
