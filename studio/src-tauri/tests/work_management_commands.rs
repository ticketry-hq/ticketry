use std::collections::{HashMap, HashSet};
use ticketry_work_management::{
    install_module_presentation_schema, install_workspace_tab_order_schema,
};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, Database, EntityTrait, PaginatorTrait,
    QueryFilter, QueryOrder, Set,
};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_edition::{has, EditionCapability};
use ticketry_entities::{
    attachment, design_document, issue, issue_type, issue_type_transition, launch_binding,
    module_presentation, project, state, worktree,
};
use ticketry_graphql_schema::initialize_with_worktracker_commands_and_install;
use ticketry_work_management::{
    append_description, archive_work_item, change_blockers, create_attachment,
    create_review_finding, create_state, create_transition, create_work_item, delete_state,
    delete_transition, delete_work_item, list_attachments, list_blockers, patch_launch_binding,
    reorder_module_presentation, reorder_work_item, reparent_work_item, replace_blockers,
    transition, update_issue_type, update_transition, update_work_item, AppendDescription,
    AttachmentStorage, BlockerChange, CreateAttachment, CreateReviewFinding, CreateState,
    CreateWorkItem, NewTransition, PatchLaunchBinding, PatchValue, ReorderWorkItem,
    ReparentWorkItem, RevisionedTransition, TransitionOrigin, TransitionPatch, TransitionWorkItem,
    UpdateIssueType, UpdateWorkItem,
};
use ticketry_work_management::{open_for_commands, update_workspace_tab_order};

const PROJECT: &str = "10000000000000000000000000000000";
const TASK_TYPE: &str = "30000000000000000000000000000001";
const OTHER_TASK_TYPE: &str = "30000000000000000000000000000002";
const MODULE_TYPE: &str = "30000000000000000000000000000003";
const BACKLOG: &str = "40000000000000000000000000000001";
const DONE: &str = "40000000000000000000000000000002";
const READY: &str = "40000000000000000000000000000003";
const CANCELLED: &str = "40000000000000000000000000000004";

async fn module_presentation_ranks(
    database: &sea_orm::DatabaseConnection,
) -> HashMap<String, String> {
    let modules = issue::Entity::find()
        .filter(issue::Column::Type.eq("module"))
        .all(database)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.id, row.name))
        .collect::<HashMap<_, _>>();
    module_presentation::Entity::find()
        .all(database)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (modules[&row.module_id].clone(), row.rank))
        .collect()
}

async fn ordered_module_names(database: &sea_orm::DatabaseConnection) -> Vec<String> {
    let presentations = module_presentation::Entity::find()
        .order_by_asc(module_presentation::Column::Rank)
        .order_by_asc(module_presentation::Column::ModuleId)
        .all(database)
        .await
        .unwrap();
    let mut names = Vec::with_capacity(presentations.len());
    for presentation in presentations {
        names.push(
            issue::Entity::find_by_id(presentation.module_id)
                .one(database)
                .await
                .unwrap()
                .unwrap()
                .name,
        );
    }
    names
}

async fn fixture() -> (tempfile::TempDir, sea_orm::DatabaseConnection) {
    let directory = tempfile::tempdir().expect("create command fixture directory");
    let path = directory.path().join("state.db");
    let writer = Database::connect(format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .expect("open command fixture writer");
    writer
        .execute_unprepared(&format!(
            r#"
            PRAGMA journal_mode=WAL;
            PRAGMA foreign_keys=ON;
            CREATE TABLE design_documents (
                id TEXT PRIMARY KEY, module_id TEXT NOT NULL, task_id TEXT NOT NULL,
                scope TEXT NOT NULL, root_dir TEXT NOT NULL, rel_path TEXT NOT NULL,
                discovered_by_run_id TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
                content_digest TEXT
            );
            CREATE TABLE app_settings (
                scope varchar NOT NULL, "key" varchar NOT NULL,
                value varchar NOT NULL, updated_at varchar NOT NULL,
                PRIMARY KEY (scope, "key")
            );
            CREATE TABLE worktracker_provider (
                id char(32) PRIMARY KEY, slug varchar(64) NOT NULL UNIQUE,
                activated bool NOT NULL, supports_unattended bool NOT NULL
            );
            CREATE TABLE worktracker_project (
                id char(32) PRIMARY KEY,
                name varchar(255) NOT NULL, slug varchar(64) NOT NULL,
                description text NOT NULL, seq_counter integer NOT NULL,
                state_revision bigint NOT NULL, manual_module_order bool NOT NULL,
                created_at datetime NOT NULL, updated_at datetime NOT NULL,
                onboarding_required bool NOT NULL
            );
            CREATE TABLE worktracker_state (
                id char(32) PRIMARY KEY, project_id char(32) NOT NULL,
                name varchar(255) NOT NULL, "group" varchar(32) NOT NULL,
                color varchar(32) NOT NULL, sort_order integer NOT NULL,
                is_protected bool NOT NULL, created_at datetime NOT NULL,
                updated_at datetime NOT NULL
            );
            CREATE TABLE worktracker_issuetype (
                id char(32) PRIMARY KEY, project_id char(32) NOT NULL,
                name varchar(255) NOT NULL, level varchar(16) NOT NULL,
                color varchar(32) NOT NULL, sort_order integer NOT NULL,
                start_state_id char(32), workflow_revision integer NOT NULL,
                is_pathfind bool NOT NULL, created_at datetime NOT NULL,
                updated_at datetime NOT NULL
            );
            CREATE TABLE worktracker_issue (
                sprint_id char(32) NULL, id char(32) PRIMARY KEY, project_id char(32) NOT NULL,
                type varchar(10) NOT NULL, issue_type_id char(32) NOT NULL,
                parent_id char(32), module_id char(32), state_id char(32),
                state_revision bigint NOT NULL, name varchar(512) NOT NULL,
                sequence_id integer NOT NULL, is_archived bool NOT NULL,
                rank varchar(64) NOT NULL, description text NOT NULL,
                created_at datetime NOT NULL, updated_at datetime NOT NULL,
                FOREIGN KEY(parent_id) REFERENCES worktracker_issue(id) ON DELETE SET NULL
            );
            CREATE UNIQUE INDEX worktracker_issue_project_id_sequence_id_55f38730_uniq
                ON worktracker_issue(project_id, sequence_id);
            CREATE TABLE worktracker_issue_blocked_by (
                id integer PRIMARY KEY, from_issue_id char(32) NOT NULL,
                to_issue_id char(32) NOT NULL
            );
            CREATE TABLE worktracker_attachment (
                id char(32) PRIMARY KEY, issue_id char(32) NOT NULL,
                file varchar(100) NOT NULL, filename varchar(512) NOT NULL,
                mime_type varchar(255) NOT NULL, size integer, content_digest TEXT,
                created_at datetime NOT NULL,
                FOREIGN KEY(issue_id) REFERENCES worktracker_issue(id) ON DELETE CASCADE
            );
            CREATE TABLE worktracker_issuetypetransition (
                id integer PRIMARY KEY AUTOINCREMENT, issue_type_id char(32) NOT NULL,
                from_state_id char(32) NOT NULL, to_state_id char(32) NOT NULL,
                agent_allowed bool NOT NULL, handoff bool NOT NULL DEFAULT 0,
                UNIQUE(issue_type_id, from_state_id, to_state_id)
            );
            CREATE TABLE worktracker_launchbinding (
                id integer PRIMARY KEY AUTOINCREMENT, issue_type_id char(32) NOT NULL,
                state_id char(32) NOT NULL, prompt text NOT NULL,
                required_skills text NOT NULL, profile varchar(255),
                stage_skills text NOT NULL DEFAULT '[]',
                model_id char(32), reasoning_id char(32),
                auto_start bool NOT NULL, subtree_run_enabled bool NOT NULL,
                created_at datetime NOT NULL, updated_at datetime NOT NULL,
                UNIQUE(issue_type_id, state_id)
            );
            INSERT INTO worktracker_provider VALUES
                ('50000000000000000000000000000001', 'codex', 1, 1);
            INSERT INTO app_settings VALUES
                ('host', 'provider_catalog',
                 '{{"global_default":{{"provider":"codex","model":null,"reasoning":null}}}}',
                 CURRENT_TIMESTAMP);
            INSERT INTO worktracker_project VALUES
                ('{PROJECT}', 'Memory Lane',
                 'MEM', '', 20, 7, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0);
            INSERT INTO worktracker_state VALUES
                ('{BACKLOG}', '{PROJECT}', 'Backlog', 'backlog', '', 0, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{DONE}', '{PROJECT}', 'Done', 'completed', '', 1, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issuetype VALUES
                ('{TASK_TYPE}', '{PROJECT}', 'Story', 'task', '', 0, '{BACKLOG}', 1, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{OTHER_TASK_TYPE}', '{PROJECT}', 'Task', 'task', '', 1, NULL, 0, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{MODULE_TYPE}', '{PROJECT}', 'Epic', 'module', '', 2, NULL, 0, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            "#
        ))
        .await
        .expect("create Django-shaped command fixture");
    drop(writer);
    let database = open_for_commands(&path)
        .await
        .expect("open command database");
    // Every installed database holds the run table (final-schema migration
    // 0074 attaches its cleanup trigger to it), in the entity's current shape.
    let backend = database.get_database_backend();
    database
        .execute_raw(
            backend.build(
                &sea_orm::Schema::new(backend)
                    .create_table_from_entity(ticketry_entities::agent_run::Entity),
            ),
        )
        .await
        .expect("create the run table");
    install_workspace_tab_order_schema(&database)
        .await
        .expect("install workspace-tab ordering");
    install_module_presentation_schema(&database)
        .await
        .expect("install module presentation");
    ticketry_work_management::install_tag_schema(&database)
        .await
        .expect("install tag relations");
    // Every installed database stores exact text ticket numbers (final-schema
    // migration 0072) before any command writes one.
    ticketry_work_management::install_ticket_number_schema(&database)
        .await
        .expect("install exact ticket numbers");
    let issue_column_count = database
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "PRAGMA table_info(worktracker_issue)".to_owned(),
        ))
        .await
        .expect("inspect migrated Issue schema")
        .len();
    assert_eq!(issue_column_count, 17);
    (directory, database)
}

fn create_input(name: impl Into<String>) -> CreateWorkItem {
    CreateWorkItem {
        sprint_id: None,
        project_id: PROJECT.to_owned(),
        name: name.into(),
        issue_type_id: TASK_TYPE.to_owned(),
        description: None,
        state_id: None,
        parent_id: None,
    }
}

async fn install_worktrees(database: &sea_orm::DatabaseConnection) {
    database
        .execute_unprepared(
            r#"
            CREATE TABLE worktrees (
                id char(32) PRIMARY KEY, task_id char(32) NOT NULL,
                workspace_slug char(32), project_id char(32), module_id char(32),
                ticket_seq integer, repo_root text NOT NULL, path text NOT NULL,
                branch text NOT NULL, base_branch text NOT NULL, base_commit text NOT NULL,
                status varchar(32) NOT NULL, ephemeral bool NOT NULL,
                created_at varchar(64) NOT NULL, updated_at varchar(64) NOT NULL,
                pull_request_url text
            );
            "#,
        )
        .await
        .unwrap();
}

const TARGET_DOCUMENT: &str = "document-target";
const FOREIGN_DOCUMENT: &str = "document-foreign";
const TARGET_TERMINAL: &str = "terminal-target";
const FOREIGN_TERMINAL: &str = "terminal-foreign";

async fn seed_workspace_identities(
    database: &sea_orm::DatabaseConnection,
    target: &str,
    foreign: &str,
) {
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO design_documents
                (id, module_id, task_id, scope, root_dir, rel_path, created_at, updated_at)
            VALUES
                ('{TARGET_DOCUMENT}', '', '{target}', 'task', '', 'target.md', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{FOREIGN_DOCUMENT}', '', '{foreign}', 'task', '', 'foreign.md', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO agent_runs (id, issue_id, status, started_at, scope) VALUES
                ('{TARGET_TERMINAL}', '{target}', 'running', CURRENT_TIMESTAMP, 'task'),
                ('{FOREIGN_TERMINAL}', '{foreign}', 'running', CURRENT_TIMESTAMP, 'task');
            "#
        ))
        .await
        .expect("seed workspace identity owners");
}

#[tokio::test]
async fn workspace_tab_order_preserves_owned_dormant_tabs_prunes_unknown_and_rejects_foreign() {
    let (_directory, database) = fixture().await;
    let target = create_work_item(&database, create_input("Workspace target"), None)
        .await
        .unwrap();
    let foreign = create_work_item(&database, create_input("Workspace foreign"), None)
        .await
        .unwrap();
    seed_workspace_identities(&database, &target, &foreign).await;
    let before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;
    let expected = serde_json::json!([
        {"kind": "terminal", "id": TARGET_TERMINAL},
        {"kind": "details"},
        {"kind": "doc", "id": TARGET_DOCUMENT}
    ]);

    update_workspace_tab_order(
        &database,
        &target,
        serde_json::json!([
            {"kind": "terminal", "id": TARGET_TERMINAL},
            {"kind": "doc", "id": "missing-document"},
            {"kind": "details"},
            {"kind": "terminal", "id": "missing-terminal"},
            {"kind": "doc", "id": TARGET_DOCUMENT}
        ]),
        None,
    )
    .await
    .unwrap();
    let stored = issue::Entity::find_by_id(&target)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.workspace_tab_order, expected);
    assert_eq!(stored.state_revision, before + 1);

    update_workspace_tab_order(&database, &target, expected.clone(), None)
        .await
        .expect("reopening the same order is a no-op");
    assert_eq!(
        project::Entity::find_by_id(PROJECT)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .state_revision,
        before + 1
    );

    let error = update_workspace_tab_order(
        &database,
        &target,
        serde_json::json!([{"kind": "doc", "id": FOREIGN_DOCUMENT}]),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code(), "foreign_scope");
    assert_eq!(
        issue::Entity::find_by_id(&target)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workspace_tab_order,
        expected
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_workspace_tab_writes_serialize_and_allocate_distinct_revisions() {
    let (_directory, database) = fixture().await;
    let target = create_work_item(&database, create_input("Concurrent workspace"), None)
        .await
        .unwrap();
    let foreign = create_work_item(&database, create_input("Identity owner fixture"), None)
        .await
        .unwrap();
    seed_workspace_identities(&database, &target, &foreign).await;
    let before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;
    let left = serde_json::json!([
        {"kind": "details"},
        {"kind": "doc", "id": TARGET_DOCUMENT}
    ]);
    let right = serde_json::json!([
        {"kind": "doc", "id": TARGET_DOCUMENT},
        {"kind": "details"}
    ]);

    let (left_result, right_result) = tokio::join!(
        update_workspace_tab_order(&database, &target, left.clone(), None),
        update_workspace_tab_order(&database, &target, right.clone(), None)
    );
    left_result.unwrap();
    right_result.unwrap();

    let stored = issue::Entity::find_by_id(&target)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(stored.workspace_tab_order == left || stored.workspace_tab_order == right);
    assert_eq!(stored.state_revision, before + 2);
    assert_eq!(
        project::Entity::find_by_id(PROJECT)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .state_revision,
        before + 2
    );
}

#[tokio::test]
async fn graphql_reads_and_restricted_update_share_the_workspace_tab_order_model_field() {
    let (directory, database) = fixture().await;
    let target = create_work_item(&database, create_input("GraphQL workspace"), None)
        .await
        .unwrap();
    let foreign = create_work_item(&database, create_input("GraphQL foreign"), None)
        .await
        .unwrap();
    seed_workspace_identities(&database, &target, &foreign).await;
    let api = TransportApiImpl::new();
    let _runtime = initialize_with_worktracker_commands_and_install(
        &directory.path().join("rust-core.sqlite3"),
        &directory.path().join("state.db"),
        &directory.path().join("media"),
        &api,
    )
    .await
    .unwrap();
    let mutation = r#"
        mutation SaveWorkspace($id: String!, $order: Json!) {
          update_work_item(id: $id, workspace_tab_order: $order) {
            id
            workspace_tab_order: workspaceTabOrder
          }
        }
    "#;
    let execute = |query: &str, variables: serde_json::Value| {
        api.clone().graphql_execute(
            serde_json::json!({"query": query, "variables": variables}).to_string(),
        )
    };

    let updated: serde_json::Value = serde_json::from_str(
        &execute(
            mutation,
            serde_json::json!({
                "id": target,
                "order": [
                    {"kind": "details"},
                    {"kind": "doc", "id": "missing-document"},
                    {"kind": "terminal", "id": TARGET_TERMINAL}
                ]
            }),
        )
        .await,
    )
    .unwrap();
    assert!(updated.get("errors").is_none(), "{updated:#}");
    assert_eq!(
        updated["data"]["update_work_item"]["workspace_tab_order"],
        serde_json::json!([
            {"kind": "details"},
            {"kind": "terminal", "id": TARGET_TERMINAL}
        ])
    );

    let read: serde_json::Value = serde_json::from_str(
        &execute(
            r#"query ReadWorkspace($id: String!) {
                worktrackerIssue(filters: { id: { eq: $id } }) {
                  nodes { workspace_tab_order: workspaceTabOrder }
                }
            }"#,
            serde_json::json!({"id": target}),
        )
        .await,
    )
    .unwrap();
    assert!(read.get("errors").is_none(), "{read:#}");
    assert_eq!(
        read["data"]["worktrackerIssue"]["nodes"][0]["workspace_tab_order"],
        updated["data"]["update_work_item"]["workspace_tab_order"]
    );

    let foreign: serde_json::Value = serde_json::from_str(
        &execute(
            mutation,
            serde_json::json!({
                "id": target,
                "order": [{"kind": "doc", "id": FOREIGN_DOCUMENT}]
            }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(foreign["errors"][0]["extensions"]["code"], "foreign_scope");

    let malformed: serde_json::Value = serde_json::from_str(
        &execute(
            mutation,
            serde_json::json!({
                "id": target,
                "order": [{"kind": "details"}, {"kind": "details"}]
            }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(
        malformed["errors"][0]["extensions"]["field"],
        "workspace_tab_order"
    );
}

#[tokio::test]
async fn catalogue_creation_validates_groups_levels_and_appends_orders() {
    let (_directory, database) = fixture().await;
    let state_id = create_state(
        &database,
        CreateState {
            project_id: PROJECT.to_owned(),
            name: "Ready".to_owned(),
            group: "unstarted".to_owned(),
            color: None,
        },
        None,
    )
    .await
    .unwrap();
    let created_state = state::Entity::find_by_id(state_id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created_state.sort_order, 2);
    assert!(!created_state.color.is_empty());
    assert!(!created_state.is_protected);

    let created_type = issue_type::ActiveModel {
        project_id: Set(PROJECT.to_owned()),
        name: Set("Implementation".to_owned()),
        level: Set("task".to_owned()),
        color: Set("#123456".to_owned()),
        ..Default::default()
    }
    .insert(&database)
    .await
    .unwrap();
    assert_eq!(created_type.sort_order, 2);
    assert_eq!(created_type.color, "#123456");

    let invalid = create_state(
        &database,
        CreateState {
            project_id: PROJECT.to_owned(),
            name: "Unknown".to_owned(),
            group: "invented".to_owned(),
            color: None,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code(), "validation");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_creates_allocate_one_shared_sequence_and_revision_each() {
    let (_directory, database) = fixture().await;
    let mut creates = Vec::new();
    for index in 0..12 {
        let database = database.clone();
        creates.push(tokio::spawn(async move {
            create_work_item(&database, create_input(format!("Item {index}")), None).await
        }));
    }
    let mut ids = Vec::new();
    for create in creates {
        ids.push(create.await.unwrap().unwrap());
    }

    let rows = issue::Entity::find()
        .filter(issue::Column::Id.is_in(ids))
        .all(&database)
        .await
        .unwrap();
    assert_eq!(rows.len(), 12);
    assert_eq!(
        rows.iter()
            .map(|row| row.sequence_id.decimal())
            .collect::<HashSet<_>>()
            .len(),
        12
    );
    assert_eq!(
        rows.iter().filter_map(|row| row.sequence_id.as_i32()).min(),
        Some(21)
    );
    assert_eq!(
        rows.iter().filter_map(|row| row.sequence_id.as_i32()).max(),
        Some(32)
    );
    assert_eq!(rows.iter().map(|row| row.state_revision).min(), Some(8));
    assert_eq!(rows.iter().map(|row| row.state_revision).max(), Some(19));
    let project = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((project.seq_counter, project.state_revision), (32, 19));
}

#[tokio::test]
async fn validation_failure_rolls_back_counters_and_typed_edits_advance_revision() {
    let (_directory, database) = fixture().await;
    let mut invalid = create_input("Wrong birth");
    invalid.state_id = Some(DONE.to_owned());
    let error = create_work_item(&database, invalid, None)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "illegal_birth");
    let project = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((project.seq_counter, project.state_revision), (20, 7));

    let id = create_work_item(&database, create_input("  New item  "), None)
        .await
        .unwrap();
    let created = issue::Entity::find_by_id(&id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.name, "New item");
    assert_eq!(created.sequence_id.as_i32(), Some(21));
    assert_eq!(created.state_id.as_deref(), Some(BACKLOG));
    assert_eq!(created.state_revision, 8);
    assert!(!created.rank.is_empty());

    update_work_item(
        &database,
        UpdateWorkItem {
            id: id.clone(),
            name: Some("Renamed".to_owned()),
            description: Some("Body".to_owned()),
            issue_type_id: Some(OTHER_TASK_TYPE.to_owned()),
        },
        None,
    )
    .await
    .unwrap();
    let updated = issue::Entity::find_by_id(&id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (updated.name.as_str(), updated.description.as_str()),
        ("Renamed", "Body")
    );
    assert_eq!(updated.issue_type_id, OTHER_TASK_TYPE);
    assert_eq!(updated.state_revision, 9);

    let wrong_level = update_work_item(
        &database,
        UpdateWorkItem {
            id,
            name: None,
            description: None,
            issue_type_id: Some(MODULE_TYPE.to_owned()),
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(wrong_level.code(), "validation");
}

#[tokio::test]
async fn create_work_item_accepts_a_top_level_module_type() {
    let (_directory, database) = fixture().await;
    let id = create_work_item(
        &database,
        CreateWorkItem {
            sprint_id: None,
            project_id: PROJECT.to_owned(),
            name: "  General  ".to_owned(),
            issue_type_id: MODULE_TYPE.to_owned(),
            description: None,
            state_id: None,
            parent_id: None,
        },
        None,
    )
    .await
    .unwrap();

    let created = issue::Entity::find_by_id(id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.name, "General");
    assert_eq!(created.r#type, "module");
    assert_eq!(created.issue_type_id, MODULE_TYPE);
    assert!(created.parent_id.is_none());
    assert!(created.module_id.is_none());
    assert!(created.state_id.is_none());
}

#[tokio::test]
async fn hierarchy_create_reparent_detach_repairs_deep_module_ancestry_across_restart() {
    let (directory, database) = fixture().await;
    install_worktrees(&database).await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('20000000000000000000000000000001','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,1,'Module A',1,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('20000000000000000000000000000002','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,2,'Module B',2,0,'b','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000001','{PROJECT}','task','{TASK_TYPE}','20000000000000000000000000000002','20000000000000000000000000000002','{BACKLOG}',3,'Earlier sibling',3,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000002','{PROJECT}','task','{TASK_TYPE}','20000000000000000000000000000002','20000000000000000000000000000002','{BACKLOG}',4,'Later sibling',4,0,'c','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]');
            "#
        ))
        .await
        .unwrap();

    let mut root_input = create_input("Root");
    root_input.parent_id = Some("20000000-0000-0000-0000-000000000001".to_owned());
    let root = create_work_item(&database, root_input, None).await.unwrap();
    let mut child_input = create_input("Child");
    child_input.parent_id = Some(root.clone());
    let child = create_work_item(&database, child_input, None)
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('60000000000000000000000000000001','{PROJECT}','module','{MODULE_TYPE}','{child}','20000000000000000000000000000001',NULL,5,'Nested module',30,0,'m','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]')"
        ))
        .await
        .unwrap();
    let mut nested_child_input = create_input("Nested child");
    nested_child_input.parent_id = Some("60000000-0000-0000-0000-000000000001".to_owned());
    let nested_child = create_work_item(&database, nested_child_input, None)
        .await
        .unwrap();
    let mut unrelated_input = create_input("Unrelated");
    unrelated_input.parent_id = Some("20000000-0000-0000-0000-000000000001".to_owned());
    let unrelated = create_work_item(&database, unrelated_input, None)
        .await
        .unwrap();
    let unrelated_before = issue::Entity::find_by_id(&unrelated)
        .one(&database)
        .await
        .unwrap()
        .unwrap();

    reparent_work_item(
        &database,
        ReparentWorkItem {
            id: root.clone(),
            parent_id: Some("20000000-0000-0000-0000-000000000002".to_owned()),
            before_id: Some("50000000-0000-0000-0000-000000000001".to_owned()),
            after_id: Some("50000000-0000-0000-0000-000000000002".to_owned()),
        },
        None,
    )
    .await
    .unwrap();

    let moved = issue::Entity::find_by_id(&root)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    let repaired_child = issue::Entity::find_by_id(&child)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    let nested_module = issue::Entity::find_by_id("60000000000000000000000000000001")
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    let nested_descendant = issue::Entity::find_by_id(&nested_child)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        moved.parent_id.as_deref(),
        Some("20000000000000000000000000000002")
    );
    assert_eq!(
        moved.module_id.as_deref(),
        Some("20000000000000000000000000000002")
    );
    assert!(moved.rank.as_str() > "a" && moved.rank.as_str() < "c");
    assert_eq!(repaired_child.module_id, moved.module_id);
    assert_eq!(nested_module.module_id, moved.module_id);
    assert_eq!(
        nested_descendant.module_id.as_deref(),
        Some("60000000000000000000000000000001")
    );
    assert_eq!(
        issue::Entity::find_by_id(&unrelated)
            .one(&database)
            .await
            .unwrap()
            .unwrap(),
        unrelated_before
    );

    drop(database);
    let database = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    reparent_work_item(
        &database,
        ReparentWorkItem {
            id: root.clone(),
            parent_id: None,
            before_id: None,
            after_id: None,
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        issue::Entity::find_by_id(&root)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .module_id,
        None
    );
    assert_eq!(
        issue::Entity::find_by_id(&child)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .module_id,
        None
    );
    assert_eq!(
        issue::Entity::find_by_id(&nested_child)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .module_id
            .as_deref(),
        Some("60000000000000000000000000000001")
    );
}

#[tokio::test]
async fn live_worktrees_block_cross_module_reparent_and_detach_atomically() {
    for status in ["active", "conflict"] {
        for destination in [Some("20000000000000000000000000000002".to_owned()), None] {
            let (_directory, database) = fixture().await;
            install_worktrees(&database).await;
            database
                .execute_unprepared(&format!(
                    r#"
                    INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('20000000000000000000000000000001','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,1,'Module A',1,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                        ('20000000000000000000000000000002','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,2,'Module B',2,0,'b','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                        ('50000000000000000000000000000001','{PROJECT}','task','{TASK_TYPE}','20000000000000000000000000000001','20000000000000000000000000000001','{BACKLOG}',3,'Task',3,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]');
                    INSERT INTO worktrees VALUES
                        ('70000000000000000000000000000001','50000000000000000000000000000001','mem','{PROJECT}','20000000000000000000000000000001',3,'/repo','/worktree','branch','main','abc','{status}',0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,NULL);
                    "#
                ))
                .await
                .unwrap();
            let issue_before = issue::Entity::find_by_id("50000000000000000000000000000001")
                .one(&database)
                .await
                .unwrap()
                .unwrap();
            let revision_before = project::Entity::find_by_id(PROJECT)
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .state_revision;
            let worktree_before = worktree::Entity::find_by_id("70000000000000000000000000000001")
                .one(&database)
                .await
                .unwrap()
                .unwrap();

            let error = reparent_work_item(
                &database,
                ReparentWorkItem {
                    id: issue_before.id.clone(),
                    parent_id: destination,
                    before_id: None,
                    after_id: None,
                },
                None,
            )
            .await
            .unwrap_err();

            assert_eq!(
                error.to_string(),
                "Close or discard the task worktree before moving it to another module."
            );
            assert_eq!(
                issue::Entity::find_by_id(&issue_before.id)
                    .one(&database)
                    .await
                    .unwrap()
                    .unwrap(),
                issue_before
            );
            assert_eq!(
                project::Entity::find_by_id(PROJECT)
                    .one(&database)
                    .await
                    .unwrap()
                    .unwrap()
                    .state_revision,
                revision_before
            );
            assert_eq!(
                worktree::Entity::find_by_id(&worktree_before.id)
                    .one(&database)
                    .await
                    .unwrap()
                    .unwrap(),
                worktree_before
            );
        }
    }
}

#[tokio::test]
async fn a_live_worktree_allows_same_module_reparenting() {
    let (_directory, database) = fixture().await;
    install_worktrees(&database).await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('20000000000000000000000000000001','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,1,'Module A',1,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000001','{PROJECT}','task','{TASK_TYPE}','20000000000000000000000000000001','20000000000000000000000000000001','{BACKLOG}',2,'Parent A',2,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000002','{PROJECT}','task','{TASK_TYPE}','20000000000000000000000000000001','20000000000000000000000000000001','{BACKLOG}',3,'Parent B',3,0,'b','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000003','{PROJECT}','task','{TASK_TYPE}','50000000000000000000000000000001','20000000000000000000000000000001','{BACKLOG}',4,'Task',4,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('50000000000000000000000000000004','{PROJECT}','task','{TASK_TYPE}','50000000000000000000000000000002','20000000000000000000000000000001','{BACKLOG}',5,'Sibling',5,0,'b','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]');
            INSERT INTO worktrees VALUES
                ('70000000000000000000000000000001','50000000000000000000000000000003','mem','{PROJECT}','20000000000000000000000000000001',4,'/repo','/worktree','branch','main','abc','active',0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,NULL);
            "#
        ))
        .await
        .unwrap();

    reparent_work_item(
        &database,
        ReparentWorkItem {
            id: "50000000000000000000000000000003".to_owned(),
            parent_id: Some("50000000000000000000000000000002".to_owned()),
            before_id: None,
            after_id: None,
        },
        None,
    )
    .await
    .unwrap();

    let moved = issue::Entity::find_by_id("50000000000000000000000000000003")
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        moved.parent_id.as_deref(),
        Some("50000000000000000000000000000002")
    );
    assert_eq!(
        moved.module_id.as_deref(),
        Some("20000000000000000000000000000001")
    );

    reparent_work_item(
        &database,
        ReparentWorkItem {
            id: moved.id.clone(),
            parent_id: moved.parent_id.clone(),
            before_id: Some("50000000000000000000000000000004".to_owned()),
            after_id: None,
        },
        None,
    )
    .await
    .unwrap();
    assert_ne!(
        issue::Entity::find_by_id(moved.id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .rank,
        moved.rank
    );
}

#[tokio::test]
async fn invalid_hierarchy_targets_and_foreign_creation_are_atomic() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_project VALUES
                ('11000000000000000000000000000000','Foreign','FOREIGN','',1,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0);
            INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('20000000000000000000000000000001','{PROJECT}','module','{MODULE_TYPE}',NULL,NULL,NULL,1,'Module',1,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('21000000000000000000000000000001','11000000000000000000000000000000','module','{MODULE_TYPE}',NULL,NULL,NULL,0,'Foreign module',1,0,'a','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]'),
                ('22000000000000000000000000000001','{PROJECT}','task','{TASK_TYPE}',NULL,'ffffffffffffffffffffffffffffffff','{BACKLOG}',0,'Stale module parent',2,0,'b','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,'[]');
            "#
        ))
        .await
        .unwrap();
    let mut root_input = create_input("Root");
    root_input.parent_id = Some("20000000000000000000000000000001".to_owned());
    let root = create_work_item(&database, root_input, None).await.unwrap();
    let mut child_input = create_input("Child");
    child_input.parent_id = Some(root.clone());
    let child = create_work_item(&database, child_input, None)
        .await
        .unwrap();
    let before = issue::Entity::find()
        .filter(issue::Column::Id.is_in([root.clone(), child.clone()]))
        .order_by_asc(issue::Column::Id)
        .all(&database)
        .await
        .unwrap();
    let revision_before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;

    for parent_id in [
        root.clone(),
        child.clone(),
        "21000000000000000000000000000001".to_owned(),
        "ffffffffffffffffffffffffffffffff".to_owned(),
    ] {
        assert!(reparent_work_item(
            &database,
            ReparentWorkItem {
                id: root.clone(),
                parent_id: Some(parent_id),
                before_id: None,
                after_id: None,
            },
            None,
        )
        .await
        .is_err());
    }
    let after = issue::Entity::find()
        .filter(issue::Column::Id.is_in([root, child]))
        .order_by_asc(issue::Column::Id)
        .all(&database)
        .await
        .unwrap();
    assert_eq!(after, before);
    assert_eq!(
        project::Entity::find_by_id(PROJECT)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .state_revision,
        revision_before
    );

    let project_before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    for parent_id in [
        "21000000000000000000000000000001",
        "22000000000000000000000000000001",
    ] {
        let mut invalid_create = create_input("Rejected");
        invalid_create.parent_id = Some(parent_id.to_owned());
        assert_eq!(
            create_work_item(&database, invalid_create, None)
                .await
                .unwrap_err()
                .code(),
            "validation"
        );
    }
    assert_eq!(
        project::Entity::find_by_id(PROJECT)
            .one(&database)
            .await
            .unwrap()
            .unwrap(),
        project_before
    );
}

#[tokio::test]
async fn task_reorder_matches_django_boundaries_and_rolls_back_invalid_neighbors() {
    let (_directory, database) = fixture().await;
    let a = create_work_item(&database, create_input("A"), None)
        .await
        .unwrap();
    let b = create_work_item(&database, create_input("B"), None)
        .await
        .unwrap();
    let c = create_work_item(&database, create_input("C"), None)
        .await
        .unwrap();

    reorder_work_item(
        &database,
        ReorderWorkItem {
            id: c.clone(),
            before_id: None,
            after_id: Some(a.clone()),
            initial_order_ids: None,
        },
        None,
    )
    .await
    .unwrap();
    let top = issue::Entity::find_by_id(&c)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    let first = issue::Entity::find_by_id(&a)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(top.rank < first.rank);

    reorder_work_item(
        &database,
        ReorderWorkItem {
            id: c.clone(),
            before_id: Some(b.clone()),
            after_id: None,
            initial_order_ids: None,
        },
        None,
    )
    .await
    .unwrap();
    let bottom = issue::Entity::find_by_id(&c)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    let before = issue::Entity::find_by_id(&b)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(bottom.rank > before.rank);

    let ranks_before = issue::Entity::find()
        .filter(issue::Column::Id.is_in([a.clone(), b.clone(), c.clone()]))
        .order_by_asc(issue::Column::Id)
        .all(&database)
        .await
        .unwrap();
    let revision_before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;
    let invalid = reorder_work_item(
        &database,
        ReorderWorkItem {
            id: a,
            before_id: Some(c),
            after_id: Some(b),
            initial_order_ids: None,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code(), "validation");
    assert_eq!(
        issue::Entity::find()
            .filter(
                issue::Column::Id.is_in(
                    ranks_before
                        .iter()
                        .map(|row| row.id.clone())
                        .collect::<Vec<_>>()
                )
            )
            .order_by_asc(issue::Column::Id)
            .all(&database)
            .await
            .unwrap(),
        ranks_before
    );
    assert_eq!(
        project::Entity::find_by_id(PROJECT)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .state_revision,
        revision_before
    );
}

#[tokio::test]
async fn task_reorder_repairs_duplicate_sibling_ranks() {
    let (_directory, database) = fixture().await;
    let a = create_work_item(&database, create_input("A"), None)
        .await
        .unwrap();
    let b = create_work_item(&database, create_input("B"), None)
        .await
        .unwrap();
    let c = create_work_item(&database, create_input("C"), None)
        .await
        .unwrap();

    for id in [&a, &b, &c] {
        let row = issue::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap();
        let mut active: issue::ActiveModel = row.into();
        active.rank = Set("V".to_owned());
        active.update(&database).await.unwrap();
    }

    // Equal nonempty ranks are ordered by identity, ascending, because ticket
    // numbers can differ per Mac while identities do not (CDN-3672). Ids are
    // random, so derive which of A and B the list shows first.
    let (first, second) = if a < b { (&a, &b) } else { (&b, &a) };
    reorder_work_item(
        &database,
        ReorderWorkItem {
            id: c.clone(),
            before_id: Some(first.clone()),
            after_id: Some(second.clone()),
            initial_order_ids: None,
        },
        None,
    )
    .await
    .unwrap();

    let ordered = issue::Entity::find()
        .filter(issue::Column::Id.is_in([a.clone(), b.clone(), c.clone()]))
        .order_by_asc(issue::Column::Rank)
        .all(&database)
        .await
        .unwrap();
    assert_eq!(
        ordered
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        [first.as_str(), c.as_str(), second.as_str()]
    );
    assert_eq!(
        ordered
            .iter()
            .map(|row| &row.rank)
            .collect::<HashSet<_>>()
            .len(),
        3
    );
}

#[tokio::test]
async fn first_module_drag_is_atomic_and_manual_order_survives_reopen() {
    let (directory, database) = fixture().await;
    let ids = [
        "20000000000000000000000000000001",
        "20000000000000000000000000000002",
        "20000000000000000000000000000003",
    ];
    for (index, (id, name)) in ids.iter().zip(["A", "B", "C"]).enumerate() {
        database
            .execute_unprepared(&format!(
                "INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('{id}', '{PROJECT}', 'module', '{MODULE_TYPE}', NULL, NULL, NULL, 0, '{name}', {}, 0, '', '', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '[]')",
                index + 1
            ))
            .await
            .unwrap();
        module_presentation::ActiveModel {
            module_id: Set((*id).to_owned()),
            rank: Set(String::new()),
            tab_hidden: Set(false),
        }
        .insert(&database)
        .await
        .unwrap();
    }

    let stale = reorder_module_presentation(
        &database,
        ReorderWorkItem {
            id: ids[0].to_owned(),
            before_id: None,
            after_id: Some(ids[2].to_owned()),
            initial_order_ids: Some(vec![ids[2].to_owned(), ids[1].to_owned()]),
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(stale.code(), "validation");
    assert!(module_presentation::Entity::find()
        .all(&database)
        .await
        .unwrap()
        .iter()
        .all(|row| row.rank.is_empty()));

    let inverted = reorder_module_presentation(
        &database,
        ReorderWorkItem {
            id: ids[0].to_owned(),
            before_id: Some(ids[1].to_owned()),
            after_id: Some(ids[2].to_owned()),
            initial_order_ids: Some(ids.iter().rev().map(|id| (*id).to_owned()).collect()),
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(inverted.code(), "validation");
    assert!(module_presentation::Entity::find()
        .all(&database)
        .await
        .unwrap()
        .iter()
        .all(|row| row.rank.is_empty()));

    reorder_module_presentation(
        &database,
        ReorderWorkItem {
            id: ids[0].to_owned(),
            before_id: None,
            after_id: Some(ids[2].to_owned()),
            initial_order_ids: Some(ids.iter().rev().map(|id| (*id).to_owned()).collect()),
        },
        None,
    )
    .await
    .unwrap();
    drop(database);

    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    assert!(module_presentation::Entity::find()
        .all(&reopened)
        .await
        .unwrap()
        .iter()
        .all(|row| !row.rank.is_empty()));
    let durable_order = ordered_module_names(&reopened).await;
    assert_eq!(durable_order, ["A", "C", "B"]);

    let fixed = module_presentation_ranks(&reopened).await;
    reorder_module_presentation(
        &reopened,
        ReorderWorkItem {
            id: ids[0].to_owned(),
            before_id: Some(ids[2].to_owned()),
            after_id: Some(ids[1].to_owned()),
            initial_order_ids: Some(vec![ids[0].to_owned()]),
        },
        None,
    )
    .await
    .unwrap();
    let later = module_presentation_ranks(&reopened).await;
    assert_eq!(later["B"], fixed["B"]);
    assert_eq!(later["C"], fixed["C"]);
    assert_ne!(later["A"], fixed["A"]);
}

#[tokio::test]
async fn archive_cascades_delete_rejects_children_and_attachment_materializes_first() {
    let (directory, database) = fixture().await;
    let parent = create_work_item(&database, create_input("Parent"), None)
        .await
        .unwrap();
    let mut child_input = create_input("Child");
    child_input.parent_id = Some(parent.clone());
    let child = create_work_item(&database, child_input, None)
        .await
        .unwrap();

    let conflict = delete_work_item(&database, &parent, None)
        .await
        .unwrap_err();
    assert_eq!(conflict.code(), "conflict");
    archive_work_item(&database, &parent, None).await.unwrap();
    assert!(
        issue::Entity::find_by_id(&parent)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .is_archived
    );
    assert!(
        issue::Entity::find_by_id(&child)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .is_archived
    );

    let blocked_root = directory.path().join("not-a-directory");
    std::fs::write(&blocked_root, b"occupied").unwrap();
    let failed = create_attachment(
        &database,
        &AttachmentStorage::new(blocked_root),
        CreateAttachment {
            issue_id: child.clone(),
            filename: "lost.txt".to_owned(),
            mime_type: Some("text/plain".to_owned()),
            content: b"never referenced".to_vec(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(failed.code(), "storage_failed");
    assert!(list_attachments(&database, &child)
        .await
        .unwrap()
        .is_empty());

    let storage = AttachmentStorage::new(directory.path().join("media"));
    let created = create_attachment(
        &database,
        &storage,
        CreateAttachment {
            issue_id: child.clone(),
            filename: "../note.txt".to_owned(),
            mime_type: Some("text/plain".to_owned()),
            content: b"hello".to_vec(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (created.filename.as_str(), created.size),
        ("note.txt", Some(5))
    );
    assert_eq!(
        std::fs::read(directory.path().join("media").join(&created.file)).unwrap(),
        b"hello"
    );
    assert_eq!(list_attachments(&database, &child).await.unwrap().len(), 1);

    let hyphenated = uuid::Uuid::parse_str(&child)
        .unwrap()
        .hyphenated()
        .to_string();
    database
        .execute_unprepared(&format!(
            "INSERT INTO design_documents (id, module_id, task_id, scope, root_dir, rel_path, created_at, updated_at)
             VALUES ('doc-child', '{parent}', '{hyphenated}', 'task', '/root', 'spec.md', '2026-01-01', '2026-01-01'),
                    ('doc-other', '{parent}', 'other-task', 'task', '/root', 'other.md', '2026-01-01', '2026-01-01')"
        ))
        .await
        .unwrap();

    delete_work_item(&database, &child, None).await.unwrap();
    assert!(attachment::Entity::find_by_id(created.id)
        .one(&database)
        .await
        .unwrap()
        .is_none());
    let remaining = design_document::Entity::find()
        .all(&database)
        .await
        .unwrap();
    assert_eq!(
        remaining
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        vec!["doc-other"],
        "deleting a task removes its own document metadata only"
    );
    delete_work_item(&database, &parent, None).await.unwrap();
    assert!(design_document::Entity::find()
        .all(&database)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn graphql_project_updates_preserve_results_errors_and_atomicity() {
    let (directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_project SET onboarding_required=1 WHERE id='{PROJECT}'"
        ))
        .await
        .unwrap();
    let api = TransportApiImpl::new();
    initialize_with_worktracker_commands_and_install(
        &directory.path().join("rust-core.sqlite3"),
        &directory.path().join("state.db"),
        &directory.path().join("media"),
        &api,
    )
    .await
    .unwrap();

    let execute = |query: String| {
        api.clone()
            .graphql_execute(serde_json::json!({"query": query}).to_string())
    };
    let acknowledged: serde_json::Value = serde_json::from_str(
        &execute(format!(
            "mutation {{ acknowledge_onboarding(project_id: \"{PROJECT}\") {{ id slug onboarding_required: onboardingRequired }} }}"
        ))
        .await,
    )
    .unwrap();
    assert!(acknowledged.get("errors").is_none(), "{acknowledged}");
    assert_eq!(
        acknowledged["data"]["acknowledge_onboarding"],
        serde_json::json!({
            "id": "10000000-0000-0000-0000-000000000000",
            "slug": "MEM",
            "onboarding_required": false,
        })
    );

    let updated: serde_json::Value = serde_json::from_str(
        &execute(format!(
            "mutation {{ update_project(id: \"{PROJECT}\", name: \"  Renamed  \", description: \"Kept\") {{ id name slug description }} }}"
        ))
        .await,
    )
    .unwrap();
    assert!(updated.get("errors").is_none(), "{updated}");
    assert_eq!(
        updated["data"]["update_project"],
        serde_json::json!({
            "id": "10000000-0000-0000-0000-000000000000",
            "name": "Renamed",
            "slug": "MEM",
            "description": "Kept",
        })
    );

    let rejected: serde_json::Value = serde_json::from_str(
        &execute(format!(
            "mutation {{ update_project(id: \"{PROJECT}\", name: \"   \", description: \"Must not commit\") {{ id }} }}"
        ))
        .await,
    )
    .unwrap();
    assert_eq!(
        rejected["errors"][0]["extensions"],
        serde_json::json!({"code": "field_validation", "field": "name"})
    );
    let stored = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.name.as_str(), stored.description.as_str()),
        ("Renamed", "Kept")
    );
    assert!(!stored.onboarding_required);

    let missing: serde_json::Value = serde_json::from_str(
        &execute(
            "mutation { update_project(id: \"ffffffff-ffff-ffff-ffff-ffffffffffff\", name: \"Missing\") { id } }"
                .to_owned(),
        )
        .await,
    )
    .unwrap();
    assert_eq!(missing["errors"][0]["message"], "Project not found.");
    assert_eq!(missing["errors"][0]["extensions"]["code"], "not_found");
}

#[tokio::test]
async fn graphql_exposes_only_authored_mutations_and_structured_errors() {
    let (directory, database) = fixture().await;
    install_worktrees(&database).await;
    database
        .execute_unprepared(&format!(
            "INSERT INTO worktracker_state VALUES ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    let module_ids = [
        "20000000000000000000000000000001",
        "20000000000000000000000000000002",
        "20000000000000000000000000000003",
    ];
    for (index, (id, name)) in module_ids.iter().zip(["A", "B", "C"]).enumerate() {
        database
            .execute_unprepared(&format!(
                "INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('{id}', '{PROJECT}', 'module', '{MODULE_TYPE}', NULL, NULL, NULL, 0, '{name}', {}, 0, '', '', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '[]')",
                index + 1
            ))
            .await
            .unwrap();
        module_presentation::ActiveModel {
            module_id: Set((*id).to_owned()),
            rank: Set(String::new()),
            tab_hidden: Set(false),
        }
        .insert(&database)
        .await
        .unwrap();
    }
    let api = TransportApiImpl::new();
    initialize_with_worktracker_commands_and_install(
        &directory.path().join("rust-core.sqlite3"),
        &directory.path().join("state.db"),
        &directory.path().join("media"),
        &api,
    )
    .await
    .unwrap();

    let schema: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": "{ __schema { mutationType { fields { name } } } workItemType: __type(name: \"WorkItem\") { name } }"
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    let fields = schema["data"]["__schema"]["mutationType"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect::<HashSet<_>>();
    assert!(schema["data"]["workItemType"].is_null());
    for field in [
        "create_project",
        "create_state",
        "worktrackerIssuetypeCreateOne",
        "create_work_item",
        "update_work_item",
        "update_sprint_suggestion",
        "create_sprint_goal",
        "update_sprint_goal",
        "delete_sprint_goal",
        "update_sprint",
        "worktrackerSprintCreateOne",
        "reorder_module_presentation",
        "reorder_sprint",
        "reorder_work_item",
        "delete_work_item",
        "remove_state_from_issue_type_workflow",
        "delete_state",
        "delete_attachment",
    ] {
        assert!(fields.contains(field), "missing authored mutation {field}");
    }
    // Attachment deletes are the one restricted identity-scoped write; the
    // generated filter-shaped mutators stay private.
    for operation in ["CreateOne", "CreateBatch", "Update", "Delete"] {
        assert!(!fields.contains(format!("worktrackerAttachment{operation}").as_str()));
    }
    assert!(!fields.contains("create_issue_type"));
    for operation in ["CreateBatch", "Update", "Delete"] {
        assert!(!fields.contains(format!("worktrackerIssuetype{operation}").as_str()));
    }
    for duplicate in [
        "archive_work_item",
        "reparent_work_item",
        "transition_work_item",
        "set_work_item_blockers",
        "add_work_item_blocker",
        "add_work_item_dependent",
        "create_attachment",
        "delete_issue_type_launch_binding",
    ] {
        assert!(
            !fields.contains(duplicate),
            "retired mutation {duplicate} must not be public"
        );
    }
    assert!(!fields
        .iter()
        .any(|field| field.contains("worktracker_issue")));

    // ST-02: persisted workflow rows are restricted model-shaped CRUD, and the
    // only workflow-scoped operation that is not row CRUD is the declared
    // reachability-pruning exception.
    let mut workflow_mutations = fields
        .iter()
        .copied()
        .filter(|field| {
            field.contains("issue_type_transition")
                || field.contains("launch_binding")
                || field.contains("issue_type_workflow")
        })
        .collect::<Vec<_>>();
    workflow_mutations.sort_unstable();
    assert_eq!(
        workflow_mutations,
        [
            "create_issue_type_transition",
            "delete_issue_type_transition",
            "remove_state_from_issue_type_workflow",
            "update_issue_type_transition",
            "upsert_issue_type_launch_binding",
        ]
    );
    assert!(
        !fields
            .iter()
            .any(|field| field.starts_with("set_issue_type")),
        "a per-field workflow mutation is still public: {fields:?}"
    );

    let issue_type_create: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": format!(
                        "mutation {{ worktrackerIssuetypeCreateOne(data: {{ projectId: \"{PROJECT}\", name: \"Generated\", level: \"task\" }}) {{ id name level color sortOrder }} }}"
                    )
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(
        issue_type_create.get("errors").is_none(),
        "{issue_type_create}"
    );
    assert_eq!(
        issue_type_create["data"]["worktrackerIssuetypeCreateOne"]["name"],
        "Generated"
    );
    assert_eq!(
        issue_type_create["data"]["worktrackerIssuetypeCreateOne"]["color"],
        ""
    );

    let workflow_write: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ create_issue_type_transition(issue_type_id: \"{TASK_TYPE}\", from_state_id: \"{BACKLOG}\", to_state_id: \"{READY}\", agent_allowed: true, handoff: true, workflow_revision: 1) {{ agent_allowed: agentAllowed handoff }} }}")
        }).to_string()).await,
    ).unwrap();
    assert_eq!(
        workflow_write["data"]["create_issue_type_transition"]["agent_allowed"],
        true
    );
    assert_eq!(
        workflow_write["data"]["create_issue_type_transition"]["handoff"],
        true
    );
    let stale_workflow_write: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ update_issue_type_transition(issue_type_id: \"{TASK_TYPE}\", from_state_id: \"{BACKLOG}\", to_state_id: \"{READY}\", agent_allowed: false, handoff: false, workflow_revision: 1) {{ id }} }}")
        }).to_string()).await,
    ).unwrap();
    assert_eq!(
        stale_workflow_write["errors"][0]["extensions"]["code"],
        "stale_revision"
    );
    let reserved_merge_write: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation($pipeline: Json) {{ upsert_issue_type_launch_binding(issue_type_id: \"{TASK_TYPE}\", state_id: \"{BACKLOG}\", workflow_revision: 2, pipeline: $pipeline) {{ id }} }}"),
            "variables": {"pipeline": {"version":1, "success_state_id":READY,
                "steps":[{"id":"10000000-0000-0000-0000-000000000001", "kind":"merge", "name":"Merge"}]}}
        }).to_string()).await,
    ).unwrap();
    assert_eq!(
        reserved_merge_write["errors"][0]["extensions"]["code"], "reserved_pipeline_step_kind",
        "{reserved_merge_write:#}"
    );
    let binding_write: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ upsert_issue_type_launch_binding(issue_type_id: \"{TASK_TYPE}\", state_id: \"{BACKLOG}\", workflow_revision: 2, prompt: \"Implement it.\", required_skills: [\"tdd\"], stage_skills: [\"  future  \", \"Future\", \"future\", \"\"] ) {{ id prompt required_skills: requiredSkills stage_skills: stageSkills }} }}")
        }).to_string()).await,
    ).unwrap();
    assert!(binding_write.get("errors").is_none(), "{binding_write:#}");
    assert_eq!(
        binding_write["data"]["upsert_issue_type_launch_binding"]["required_skills"],
        serde_json::json!(["tdd"])
    );
    assert_eq!(
        binding_write["data"]["upsert_issue_type_launch_binding"]["stage_skills"],
        serde_json::json!(["future", "Future"])
    );
    let stale_binding_write: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ upsert_issue_type_launch_binding(issue_type_id: \"{TASK_TYPE}\", state_id: \"{BACKLOG}\", workflow_revision: 2, prompt: \"Stale\") {{ id }} }}")
        }).to_string()).await,
    ).unwrap();
    assert_eq!(
        stale_binding_write["errors"][0]["extensions"]["code"],
        "stale_revision"
    );
    let unguarded_start_state: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ update_issue_type(id: \"{TASK_TYPE}\", start_state_id: \"{BACKLOG}\") {{ id }} }}")
        }).to_string()).await,
    ).unwrap();
    assert_eq!(
        unguarded_start_state["errors"][0]["extensions"]["field"],
        "workflow_revision"
    );

    let module_reorder: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": "mutation { reorder_module_presentation(module_id: \"20000000-0000-0000-0000-000000000001\", after_id: \"20000000-0000-0000-0000-000000000003\", initial_order_ids: [\"20000000-0000-0000-0000-000000000003\", \"20000000-0000-0000-0000-000000000002\", \"20000000-0000-0000-0000-000000000001\"]) { moduleId rank } }"
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(module_reorder.get("errors").is_none(), "{module_reorder}");
    assert_eq!(
        module_reorder["data"]["reorder_module_presentation"]["moduleId"],
        "20000000-0000-0000-0000-000000000001"
    );
    let manual_order: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": "{ modules: worktrackerModulepresentation(orderBy: { rank: ASC }) { nodes { module { name } } } }"
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert_eq!(
        manual_order["data"]["modules"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|module| module["module"]["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["A", "C", "B"]
    );

    let task_a = create_work_item(&database, create_input("GraphQL A"), None)
        .await
        .unwrap();
    let task_b = create_work_item(&database, create_input("GraphQL B"), None)
        .await
        .unwrap();
    let caller_update: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": include_str!("../../src/features/work-items/operations/workItems.graphql").replace(" @nonreactive", ""),
                    "operationName": "UpdateWorkTrackerWorkItemDetails",
                    "variables": {"id": task_a, "name": "GraphQL A updated"}
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(caller_update.get("errors").is_none(), "{caller_update}");
    assert_eq!(
        caller_update["data"]["update_work_item"]["name"],
        "GraphQL A updated"
    );
    let transitioned: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": format!("mutation {{ update_work_item(id: \"{task_a}\", state_id: \"{READY}\") {{ id stateId stateRevision }} }}")
        }).to_string()).await,
    ).unwrap();
    assert!(transitioned.get("errors").is_none(), "{transitioned}");
    assert_eq!(
        transitioned["data"]["update_work_item"]["stateId"],
        "40000000-0000-0000-0000-000000000003"
    );
    let task_reorder: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": format!(
                        "mutation {{ reorder_work_item(id: \"{task_b}\", after_id: \"{task_a}\") {{ id rank }} }}"
                    )
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(task_reorder.get("errors").is_none(), "{task_reorder}");
    assert!(
        task_reorder["data"]["reorder_work_item"]["rank"]
            .as_str()
            .unwrap()
            < issue::Entity::find_by_id(&task_a)
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .rank
                .as_str()
    );

    let hierarchy_move: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": format!(
                        "mutation {{ update_work_item(id: \"{task_b}\", parent_id: \"20000000-0000-0000-0000-000000000002\") {{ id parent_id: parentId module_id: moduleId }} }}"
                    )
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(hierarchy_move.get("errors").is_none(), "{hierarchy_move}");
    assert_eq!(
        hierarchy_move["data"]["update_work_item"]["module_id"],
        "20000000-0000-0000-0000-000000000002"
    );
    let hierarchy_detach: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": format!(
                        "mutation {{ update_work_item(id: \"{task_b}\", parent_id: null) {{ id parent_id: parentId module_id: moduleId }} }}"
                    )
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert!(
        hierarchy_detach.get("errors").is_none(),
        "{hierarchy_detach}"
    );
    assert!(hierarchy_detach["data"]["update_work_item"]["parent_id"].is_null());
    assert!(hierarchy_detach["data"]["update_work_item"]["module_id"].is_null());

    let created_project: serde_json::Value = serde_json::from_str(
        &api.clone()
            .graphql_execute(
                serde_json::json!({
                    "query": "mutation { create_project(name: \"Second\", slug: \"sec\") { id slug } }"
                })
                .to_string(),
            )
            .await,
    )
    .unwrap();
    assert_eq!(created_project["data"]["create_project"]["slug"], "SEC");
    let new_project_id = created_project["data"]["create_project"]["id"]
        .as_str()
        .unwrap()
        .replace('-', "");
    let command_database = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    // CODING-2860: the created project holds its edition's catalogue. Pocock
    // seeds the reviewed catalogue; core seeds only the structural `Module`
    // type. The workflow writes above already ran against authored rows.
    let (states, issue_types, launch_bindings, transitions) =
        if has(EditionCapability::ReviewedWorkflowDefaults) {
            (8, 4, 15, 23)
        } else {
            (0, 1, 0, 0)
        };

    assert_eq!(
        state::Entity::find()
            .filter(state::Column::ProjectId.eq(&new_project_id))
            .count(&command_database)
            .await
            .unwrap(),
        states
    );
    let seeded_types = issue_type::Entity::find()
        .filter(issue_type::Column::ProjectId.eq(&new_project_id))
        .all(&command_database)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.id)
        .collect::<Vec<_>>();
    assert_eq!(seeded_types.len(), issue_types);
    assert_eq!(
        launch_binding::Entity::find()
            .filter(launch_binding::Column::IssueTypeId.is_in(seeded_types.clone()))
            .count(&command_database)
            .await
            .unwrap(),
        launch_bindings
    );
    assert_eq!(
        issue_type_transition::Entity::find()
            .filter(issue_type_transition::Column::IssueTypeId.is_in(seeded_types))
            .count(&command_database)
            .await
            .unwrap(),
        transitions
    );

    let created_module: serde_json::Value = serde_json::from_str(
        &api.clone().graphql_execute(serde_json::json!({
            "query": "mutation { create_work_item(project_id: \"10000000-0000-0000-0000-000000000000\", name: \"General\", issue_type_id: \"30000000-0000-0000-0000-000000000003\") { id type stateId moduleId parentId } }"
        }).to_string()).await,
    )
    .unwrap();
    assert!(created_module.get("errors").is_none(), "{created_module}");
    assert_eq!(created_module["data"]["create_work_item"]["type"], "module");
    assert!(created_module["data"]["create_work_item"]["stateId"].is_null());
    assert!(created_module["data"]["create_work_item"]["moduleId"].is_null());
    assert!(created_module["data"]["create_work_item"]["parentId"].is_null());

    let response: serde_json::Value = serde_json::from_str(
        &api.graphql_execute(serde_json::json!({
            "query": "mutation { create_work_item(project_id: \"10000000-0000-0000-0000-000000000000\", name: \"Wrong\", issue_type_id: \"30000000-0000-0000-0000-000000000001\", state_id: \"40000000-0000-0000-0000-000000000002\") { id } }"
        }).to_string()).await,
    )
    .unwrap();
    assert_eq!(response["errors"][0]["extensions"]["code"], "illegal_birth");
    assert_eq!(response["errors"][0]["extensions"]["to"], "Done");
}

#[tokio::test]
async fn transitions_preserve_human_agent_reachability_and_cancelled_subtrees() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_state VALUES
                ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{CANCELLED}', '{PROJECT}', 'Cancelled', 'cancelled', '', 3, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issuetypetransition
                (issue_type_id, from_state_id, to_state_id, agent_allowed) VALUES
                ('{TASK_TYPE}', '{BACKLOG}', '{READY}', 0),
                ('{TASK_TYPE}', '{READY}', '{CANCELLED}', 1),
                ('{TASK_TYPE}', '{CANCELLED}', '{READY}', 1);
            UPDATE worktracker_issuetype SET start_state_id = '{DONE}' WHERE id = '{OTHER_TASK_TYPE}';
            "#
        ))
        .await
        .unwrap();
    let parent = create_work_item(&database, create_input("Parent"), None)
        .await
        .unwrap();
    let mut child_input = create_input("Child");
    child_input.parent_id = Some(parent.clone());
    let child = create_work_item(&database, child_input, None)
        .await
        .unwrap();
    replace_blockers(&database, &parent, vec![child.clone()])
        .await
        .unwrap();

    let denied = transition(
        &database,
        TransitionWorkItem {
            id: parent.clone(),
            target_state_id: READY.to_owned(),
            origin: TransitionOrigin::Agent,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(denied.code(), "human_only_transition");
    assert_eq!(denied.from_state(), Some("Backlog"));
    assert_eq!(denied.to_state(), Some("Ready"));

    transition(
        &database,
        TransitionWorkItem {
            id: parent.clone(),
            target_state_id: READY.to_owned(),
            origin: TransitionOrigin::Human,
        },
        None,
    )
    .await
    .unwrap();
    transition(
        &database,
        TransitionWorkItem {
            id: parent.clone(),
            target_state_id: CANCELLED.to_owned(),
            origin: TransitionOrigin::Agent,
        },
        None,
    )
    .await
    .unwrap();
    assert!(
        issue::Entity::find_by_id(&parent)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .is_archived
    );
    assert!(
        issue::Entity::find_by_id(&child)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .is_archived
    );

    transition(
        &database,
        TransitionWorkItem {
            id: parent.clone(),
            target_state_id: READY.to_owned(),
            origin: TransitionOrigin::Human,
        },
        None,
    )
    .await
    .unwrap();
    let restored = issue::Entity::find_by_id(&parent)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(!restored.is_archived);
    assert!(
        issue::Entity::find_by_id(&child)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .is_archived
    );

    let illegal = transition(
        &database,
        TransitionWorkItem {
            id: parent,
            target_state_id: DONE.to_owned(),
            origin: TransitionOrigin::Human,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(illegal.code(), "foreign_state");
}

#[tokio::test]
async fn protected_and_referenced_states_cannot_be_deleted() {
    let (_directory, database) = fixture().await;
    database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_state VALUES
            ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
            ('{CANCELLED}', '{PROJECT}', 'Custom', 'started', '', 3, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
    "#)).await.unwrap();
    let protected = delete_state(&database, READY).await.unwrap_err();
    assert_eq!(protected.code(), "conflict");
    assert!(protected.to_string().contains("protected"));

    create_transition(
        &database,
        NewTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: CANCELLED.to_owned(),
            agent_allowed: true,
            handoff: false,
            workflow_revision: 1,
        },
    )
    .await
    .unwrap();
    let referenced = delete_state(&database, CANCELLED).await.unwrap_err();
    assert_eq!(referenced.code(), "conflict");
    assert!(referenced.to_string().contains("workflow configuration"));
    delete_transition(
        &database,
        RevisionedTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: CANCELLED.to_owned(),
            workflow_revision: 2,
        },
    )
    .await
    .unwrap();
    delete_state(&database, CANCELLED).await.unwrap();
    assert!(state::Entity::find_by_id(CANCELLED)
        .one(&database)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn workflow_configuration_compare_and_set_is_atomic_and_prunes_unreachable_policy() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            "INSERT INTO worktracker_state VALUES ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();

    create_transition(
        &database,
        NewTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: READY.to_owned(),
            agent_allowed: true,
            handoff: false,
            workflow_revision: 1,
        },
    )
    .await
    .unwrap();
    let stale = create_transition(
        &database,
        NewTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: READY.to_owned(),
            to_state_id: DONE.to_owned(),
            agent_allowed: true,
            handoff: false,
            workflow_revision: 1,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.code(), "stale_revision");
    assert_eq!(
        issue_type_transition::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );

    patch_launch_binding(
        &database,
        PatchLaunchBinding {
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: READY.to_owned(),
            workflow_revision: 2,
            prompt: PatchValue::Value("Implement the work item.".to_owned()),
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Unset,
            model_id: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(true),
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();
    update_issue_type(
        &database,
        UpdateIssueType {
            id: TASK_TYPE.to_owned(),
            name: None,
            color: None,
            sort_order: None,
            start_state_id: Some(READY.to_owned()),
            workflow_revision: Some(3),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        issue_type_transition::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        launch_binding::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        issue_type::Entity::find_by_id(TASK_TYPE)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        4
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_workflow_edits_have_one_winner_and_one_typed_stale_result() {
    let (_directory, database) = fixture().await;
    database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_state VALUES
            ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
            ('{CANCELLED}', '{PROJECT}', 'Cancelled', 'cancelled', '', 3, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
    "#)).await.unwrap();
    let edits = [(READY, true), (CANCELLED, false)]
        .into_iter()
        .map(|(target, allowed)| {
            let database = database.clone();
            tokio::spawn(async move {
                create_transition(
                    &database,
                    NewTransition {
                        issue_type_id: TASK_TYPE.to_owned(),
                        from_state_id: BACKLOG.to_owned(),
                        to_state_id: target.to_owned(),
                        agent_allowed: allowed,
                        handoff: false,
                        workflow_revision: 1,
                    },
                )
                .await
            })
        })
        .collect::<Vec<_>>();
    let mut outcomes = Vec::new();
    for edit in edits {
        outcomes.push(edit.await.unwrap());
    }
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter_map(|result| result.as_ref().err())
            .map(|error| error.code())
            .collect::<Vec<_>>(),
        vec!["stale_revision"]
    );
    assert_eq!(
        issue_type_transition::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        issue_type::Entity::find_by_id(TASK_TYPE)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        2
    );
}

#[tokio::test]
async fn blocker_replacement_rejects_bad_graphs_atomically_and_survives_restart() {
    let (directory, database) = fixture().await;
    let a = create_work_item(&database, create_input("A"), None)
        .await
        .unwrap();
    let b = create_work_item(&database, create_input("B"), None)
        .await
        .unwrap();
    let c = create_work_item(&database, create_input("C"), None)
        .await
        .unwrap();
    let foreign = "50000000000000000000000000000009";
    database.execute_unprepared(&format!(r#"
        INSERT INTO worktracker_project VALUES
            ('11000000000000000000000000000000', 'Other', 'OTH', '', 1, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0);
        INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, created_at, updated_at, workspace_tab_order) VALUES ('{foreign}', '11000000000000000000000000000000', 'task', '{TASK_TYPE}', NULL, NULL, NULL, 0, 'Foreign', 1, 0, 'A', '', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '[]')
    "#)).await.unwrap();
    replace_blockers(&database, &a, vec![b.clone()])
        .await
        .unwrap();
    replace_blockers(&database, &b, vec![c.clone()])
        .await
        .unwrap();

    for (candidate, code) in [
        (vec![a.clone()], "blocker_cycle"),
        (vec![c.clone()], "self_blocker"),
        (vec![b.clone(), b.clone()], "duplicate_blocker"),
        (
            vec!["ffffffffffffffffffffffffffffffff".to_owned()],
            "not_found",
        ),
        (vec![foreign.to_owned()], "foreign_scope"),
    ] {
        let error = replace_blockers(&database, &c, candidate)
            .await
            .unwrap_err();
        assert_eq!(error.code(), code);
        assert!(list_blockers(&database, &c).await.unwrap().is_empty());
    }

    drop(database);
    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    assert_eq!(list_blockers(&reopened, &a).await.unwrap(), vec![b.clone()]);
    assert_eq!(list_blockers(&reopened, &b).await.unwrap(), vec![c]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn additive_blocker_changes_serialize_without_losing_edges() {
    let (_directory, database) = fixture().await;
    let task = create_work_item(&database, create_input("Blocked"), None)
        .await
        .unwrap();
    let first = create_work_item(&database, create_input("First blocker"), None)
        .await
        .unwrap();
    let second = create_work_item(&database, create_input("Second blocker"), None)
        .await
        .unwrap();

    let additions = [first.clone(), second.clone()].map(|blocker_id| {
        let database = database.clone();
        let task = task.clone();
        tokio::spawn(async move {
            change_blockers(
                &database,
                BlockerChange::Add {
                    task_id: task,
                    blocker_id,
                },
            )
            .await
        })
    });
    for addition in additions {
        addition.await.unwrap().unwrap();
    }

    let mut committed = list_blockers(&database, &task).await.unwrap();
    committed.sort();
    let mut expected = vec![first.clone(), second];
    expected.sort();
    assert_eq!(committed, expected);

    let revision_before = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;
    change_blockers(
        &database,
        BlockerChange::Add {
            task_id: task,
            blocker_id: first,
        },
    )
    .await
    .unwrap();
    let revision_after = project::Entity::find_by_id(PROJECT)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .state_revision;
    assert_eq!(revision_after, revision_before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn description_appends_serialize_without_losing_content() {
    let (_directory, database) = fixture().await;
    let mut input = create_input("Append target");
    input.description = Some("Original".to_owned());
    let task = create_work_item(&database, input, None).await.unwrap();

    let appends = ["First", "Second"].map(|new_content| {
        let database = database.clone();
        let task = task.clone();
        tokio::spawn(async move {
            append_description(
                &database,
                AppendDescription {
                    id: task,
                    new_content: new_content.to_owned(),
                },
                None,
            )
            .await
        })
    });
    for append in appends {
        append.await.unwrap().unwrap();
    }

    let description = issue::Entity::find_by_id(task)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .description;
    let sections = description.split("\n\n").collect::<HashSet<_>>();
    assert_eq!(sections, HashSet::from(["Original", "First", "Second"]));
}

#[tokio::test]
async fn review_finding_creation_owns_parent_policy_evidence_and_serial_relationship() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_state VALUES
                ('{READY}', '{PROJECT}', 'Review', 'started', '', 2, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issuetype VALUES
                ('50000000000000000000000000000001', '{PROJECT}', 'Implementation', 'task', '', 2, '{BACKLOG}', 0, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            "#
        ))
        .await
        .unwrap();
    let parent = create_work_item(&database, create_input("Reviewed story"), None)
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET state_id = '{READY}' WHERE id = '{parent}'"
        ))
        .await
        .unwrap();

    let finding = create_review_finding(
        &database,
        CreateReviewFinding {
            project_id: PROJECT.to_owned(),
            parent_id: parent.clone(),
            name: "Controller ownership".to_owned(),
            path: "studio/src-tauri/src/work_management/mcp/dispatch.rs".to_owned(),
            line_start: 10,
            line_end: 12,
            note: Some("Policy belongs in the transaction.".to_owned()),
        },
        None,
    )
    .await
    .unwrap();
    let row = issue::Entity::find_by_id(&finding)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.parent_id.as_deref(), Some(parent.as_str()));
    assert_eq!(row.issue_type_id, "50000000000000000000000000000001");
    assert_eq!(row.state_id.as_deref(), Some(BACKLOG));
    assert_eq!(
        row.description,
        "Path: studio/src-tauri/src/work_management/mcp/dispatch.rs\nLines: 10-12\nNote: Policy belongs in the transaction."
    );
    let next_finding = create_review_finding(
        &database,
        CreateReviewFinding {
            project_id: PROJECT.to_owned(),
            parent_id: parent.clone(),
            name: "Second finding".to_owned(),
            path: "studio/src-tauri/src/work_management/mcp/dispatch.rs".to_owned(),
            line_start: 20,
            line_end: 21,
            note: None,
        },
        None,
    )
    .await
    .unwrap();
    assert!(list_blockers(&database, &finding).await.unwrap().is_empty());
    assert_eq!(
        list_blockers(&database, &next_finding).await.unwrap(),
        [finding]
    );

    let error = create_review_finding(
        &database,
        CreateReviewFinding {
            project_id: PROJECT.to_owned(),
            parent_id: parent,
            name: "Bad evidence".to_owned(),
            path: "../outside.rs".to_owned(),
            line_start: 0,
            line_end: 0,
            note: None,
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code(), "malformed_path");
}

#[tokio::test]
async fn required_skill_save_gate_uses_catalog_spelling_even_when_disk_availability_differs() {
    use ticketry_provider::{
        check_skill_availability, Provider, SkillAvailabilityRequest, SkillAvailabilityStatus,
        SkillSearchEnvironment,
    };

    let (directory, database) = fixture().await;
    let module = directory.path().join("module");
    let skill_root = module.join("skills");
    for name in ["outside-catalog", "TDD"] {
        std::fs::create_dir_all(skill_root.join(name)).unwrap();
        std::fs::write(skill_root.join(name).join("SKILL.md"), "# skill\n").unwrap();
    }
    let report = check_skill_availability(&SkillAvailabilityRequest {
        provider: Provider::Codex,
        working_root: Some(module),
        names: vec![
            "outside-catalog".into(),
            "tdd".into(),
            "grill-with-docs".into(),
        ],
        environment: SkillSearchEnvironment {
            home: Some(directory.path().join("empty-home")),
            ..SkillSearchEnvironment::default()
        },
    });
    assert_eq!(report.skills[0].status, SkillAvailabilityStatus::Available);
    assert_eq!(report.skills[1].status, SkillAvailabilityStatus::Available);
    assert_eq!(report.skills[1].installed_name.as_deref(), Some("TDD"));
    assert_eq!(report.skills[2].status, SkillAvailabilityStatus::Missing);

    for identifier in ["outside-catalog", "TDD", "grill-with-docs"] {
        let result = patch_launch_binding(
            &database,
            PatchLaunchBinding {
                issue_type_id: TASK_TYPE.to_owned(),
                state_id: BACKLOG.to_owned(),
                workflow_revision: 1,
                prompt: PatchValue::Value("Implement the ticket.".to_owned()),
                required_skills: PatchValue::Value(vec![identifier.to_owned()]),
                stage_skills: PatchValue::Unset,
                pipeline: PatchValue::Unset,
                profile: PatchValue::Unset,
                model_id: PatchValue::Unset,
                reasoning_id: PatchValue::Unset,
                auto_start: PatchValue::Unset,
                subtree_run_enabled: PatchValue::Unset,
            },
        )
        .await;
        if identifier == "grill-with-docs" {
            result.expect("a pinned skill may be saved even when unavailable on disk");
        } else {
            assert_eq!(result.unwrap_err().code(), "invalid_required_skills");
        }
    }
}

#[tokio::test]
async fn launch_binding_patch_preserves_omitted_fields_and_skips_noop_revision() {
    let (_directory, database) = fixture().await;
    let created = patch_launch_binding(
        &database,
        PatchLaunchBinding {
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: BACKLOG.to_owned(),
            workflow_revision: 1,
            prompt: PatchValue::Value("Initial prompt".to_owned()),
            required_skills: PatchValue::Value(vec!["tdd".to_owned()]),
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Unset,
            model_id: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Unset,
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();
    let revision_after_create = issue_type::Entity::find_by_id(TASK_TYPE)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    assert_eq!(revision_after_create, 2);

    let unchanged = patch_launch_binding(
        &database,
        PatchLaunchBinding {
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: BACKLOG.to_owned(),
            workflow_revision: 2,
            prompt: PatchValue::Unset,
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Unset,
            model_id: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(false),
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();
    assert_eq!(unchanged, created);
    let row = launch_binding::Entity::find_by_id(created)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.prompt, "Initial prompt");
    assert_eq!(row.required_skills, serde_json::json!(["tdd"]));
    assert!(!row.auto_start);
    assert_eq!(
        issue_type::Entity::find_by_id(TASK_TYPE)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        revision_after_create
    );
}

#[tokio::test]
async fn automation_flags_ride_the_launch_binding_patch_and_need_a_configured_binding() {
    let (_directory, database) = fixture().await;
    let bare = patch_launch_binding(
        &database,
        PatchLaunchBinding {
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: BACKLOG.to_owned(),
            workflow_revision: 1,
            prompt: PatchValue::Unset,
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Unset,
            model_id: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(true),
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(bare.code(), "not_found");
    assert_eq!(
        launch_binding::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        issue_type::Entity::find_by_id(TASK_TYPE)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        1
    );

    let id = patch_launch_binding(
        &database,
        PatchLaunchBinding {
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: BACKLOG.to_owned(),
            workflow_revision: 1,
            prompt: PatchValue::Value("Implement it.".to_owned()),
            required_skills: PatchValue::Unset,
            stage_skills: PatchValue::Unset,
            pipeline: PatchValue::Unset,
            profile: PatchValue::Unset,
            model_id: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Unset,
            subtree_run_enabled: PatchValue::Unset,
        },
    )
    .await
    .unwrap();
    for (revision, auto_start, subtree_run_enabled) in [
        (2, PatchValue::Value(true), PatchValue::Unset),
        (3, PatchValue::Unset, PatchValue::Value(true)),
    ] {
        assert_eq!(
            patch_launch_binding(
                &database,
                PatchLaunchBinding {
                    issue_type_id: TASK_TYPE.to_owned(),
                    state_id: BACKLOG.to_owned(),
                    workflow_revision: revision,
                    prompt: PatchValue::Unset,
                    required_skills: PatchValue::Unset,
                    stage_skills: PatchValue::Unset,
                    pipeline: PatchValue::Unset,
                    profile: PatchValue::Unset,
                    model_id: PatchValue::Unset,
                    reasoning_id: PatchValue::Unset,
                    auto_start,
                    subtree_run_enabled,
                },
            )
            .await
            .unwrap(),
            id
        );
    }
    let row = launch_binding::Entity::find_by_id(id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.prompt, "Implement it.");
    assert!(row.auto_start);
    assert!(row.subtree_run_enabled);
}

#[tokio::test]
async fn transition_rows_reject_stale_revisions_and_unknown_rows() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(&format!(
            "INSERT INTO worktracker_state VALUES ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    let missing = update_transition(
        &database,
        TransitionPatch {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: READY.to_owned(),
            agent_allowed: Some(false),
            handoff: None,
            workflow_revision: 1,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(missing.code(), "not_found");
    // The refused claim rolled back, so the revision the caller read still holds.
    create_transition(
        &database,
        NewTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: READY.to_owned(),
            agent_allowed: true,
            handoff: false,
            workflow_revision: 1,
        },
    )
    .await
    .unwrap();
    update_transition(
        &database,
        TransitionPatch {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: READY.to_owned(),
            agent_allowed: Some(false),
            handoff: Some(true),
            workflow_revision: 2,
        },
    )
    .await
    .unwrap();
    let transition = issue_type_transition::Entity::find()
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(!transition.agent_allowed);
    assert!(transition.handoff);
    let stale = delete_transition(
        &database,
        RevisionedTransition {
            issue_type_id: TASK_TYPE.to_owned(),
            from_state_id: BACKLOG.to_owned(),
            to_state_id: READY.to_owned(),
            workflow_revision: 2,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.code(), "stale_revision");
    assert_eq!(
        issue_type_transition::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );
}

/// Composition opens exactly one writable pool and one profile store; both the
/// desktop launch command and the GraphQL schema must share them rather than
/// reopen `state.db` and re-run the launch-policy DDL per interactive launch.
#[tokio::test]
async fn composition_hands_back_the_command_connection_and_profile_store_it_opened() {
    let directory = fixture().await.0;
    let api = TransportApiImpl::new();

    let runtime = initialize_with_worktracker_commands_and_install(
        &directory.path().join("rust-core.sqlite3"),
        &directory.path().join("state.db"),
        &directory.path().join("media"),
        &api,
    )
    .await
    .unwrap();

    // The launch-policy schema already exists on the returned connection, so a
    // caller reusing it never repeats the DDL that takes an exclusive write
    // lock on a database several writers share.
    let decisions = runtime
        .commands()
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS decisions FROM ticketry_launchpolicydecision".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "decisions")
        .unwrap();
    assert_eq!(decisions, 0);

    // Composition creates no profile file: a fresh install carries no legacy
    // configuration for anything to depend on.
    assert!(!directory.path().join("profiles.json").exists());
    assert!(!directory.path().join("features.json").exists());
}

#[tokio::test]
async fn running_and_held_pipeline_block_agent_moves_and_system_success_obeys_agent_permission() {
    use ticketry_entities::stage_pipeline_run;
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    for status in ["running", "held"] {
        let (_directory, database) = fixture().await;
        database.execute_unprepared(&format!("INSERT INTO worktracker_state VALUES ('{READY}', '{PROJECT}', 'Ready', 'started', '', 2, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)")).await.unwrap();
        database
            .execute(
                &sea_orm::Schema::new(sea_orm::DbBackend::Sqlite)
                    .create_table_from_entity(stage_pipeline_run::Entity),
            )
            .await
            .unwrap();
        database.execute_unprepared(&format!("INSERT INTO worktracker_issuetypetransition (issue_type_id,from_state_id,to_state_id,agent_allowed) VALUES ('{TASK_TYPE}','{BACKLOG}','{READY}',1)")).await.unwrap();
        let task = create_work_item(&database, create_input("Pipeline child"), None)
            .await
            .unwrap();
        stage_pipeline_run::ActiveModel {
            id: Set("pipeline".to_owned()),
            decision_id: Set("decision".to_owned()),
            issue_id: Set(task.clone()),
            issue_type_id: Set(TASK_TYPE.to_owned()),
            state_id: Set(BACKLOG.to_owned()),
            workflow_revision: Set(1),
            agent_run_id: Set(None),
            worktree_id: Set(None),
            checkout_path: Set("/fixture".to_owned()),
            launch_configuration: Set("{}".to_owned()),
            pipeline_snapshot: Set("{}".to_owned()),
            status: Set(status.to_owned()),
            current_step_index: Set(0),
            held_reason: Set(None),
            created_at: Set("2026-10-13T00:00:00Z".to_owned()),
            updated_at: Set("2026-10-13T00:00:00Z".to_owned()),
        }
        .insert(&database)
        .await
        .unwrap();
        let error = transition(
            &database,
            TransitionWorkItem {
                id: task.clone(),
                target_state_id: READY.to_owned(),
                origin: TransitionOrigin::Agent,
            },
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(
            error.code(),
            if status == "held" {
                "pipeline_held"
            } else {
                "pipeline_in_progress"
            }
        );
        database
            .execute_unprepared("UPDATE worktracker_issuetypetransition SET agent_allowed=0")
            .await
            .unwrap();
        assert_eq!(
            transition(
                &database,
                TransitionWorkItem {
                    id: task.clone(),
                    target_state_id: READY.to_owned(),
                    origin: TransitionOrigin::Pipeline
                },
                None
            )
            .await
            .unwrap_err()
            .code(),
            "human_only_transition"
        );
        database
            .execute_unprepared("UPDATE worktracker_issuetypetransition SET agent_allowed=1")
            .await
            .unwrap();
        transition(
            &database,
            TransitionWorkItem {
                id: task.clone(),
                target_state_id: READY.to_owned(),
                origin: TransitionOrigin::Pipeline,
            },
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            issue::Entity::find_by_id(task.clone())
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .state_id
                .as_deref(),
            Some(READY)
        );
        assert_eq!(
            stage_pipeline_run::Entity::find_by_id("pipeline")
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .status,
            status
        );
        database.execute_unprepared(&format!("INSERT INTO worktracker_issuetypetransition (issue_type_id,from_state_id,to_state_id,agent_allowed) VALUES ('{TASK_TYPE}','{READY}','{BACKLOG}',1)")).await.unwrap();
        transition(
            &database,
            TransitionWorkItem {
                id: task,
                target_state_id: BACKLOG.to_owned(),
                origin: TransitionOrigin::Human,
            },
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            stage_pipeline_run::Entity::find_by_id("pipeline")
                .one(&database)
                .await
                .unwrap()
                .unwrap()
                .status,
            "cancelled"
        );
    }
}
