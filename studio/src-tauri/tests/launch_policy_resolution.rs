use sea_orm::{ConnectionTrait, Database, DatabaseConnection};
use ticketry_work_management::{
    mark_delivered, pending, prepare_pending_auto_starts, prepare_pending_retries, record,
    rejections_for_work_item,
};
use ticketry_work_management::{
    open_for_commands, CallerScope, LaunchPolicyRequest, LaunchPolicyResolver,
};

const PROJECT: &str = "20000000000000000000000000000000";
const TYPE: &str = "30000000000000000000000000000000";
const STATE: &str = "40000000000000000000000000000000";
const MODULE: &str = "50000000000000000000000000000000";
const TASK: &str = "60000000000000000000000000000000";
const CODEX: &str = "70000000000000000000000000000000";
const CLAUDE: &str = "70000000000000000000000000000001";
const DISABLED: &str = "70000000000000000000000000000002";
const INTERACTIVE: &str = "70000000000000000000000000000003";
const GPT: &str = "80000000000000000000000000000000";
const OPUS: &str = "80000000000000000000000000000001";
#[path = "launch_policy_resolution/chat_agent.rs"]
mod chat_agent;

const DISABLED_MODEL: &str = "80000000000000000000000000000002";
const INTERACTIVE_MODEL: &str = "80000000000000000000000000000003";
const HIGH: &str = "90000000000000000000000000000000";
const LOW: &str = "90000000000000000000000000000001";

async fn fixture() -> (tempfile::TempDir, DatabaseConnection, LaunchPolicyResolver) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.db");
    let writer = Database::connect(format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .unwrap();
    writer
        .execute_unprepared(&format!(
            r#"
            CREATE TABLE app_settings (
                scope varchar NOT NULL, "key" varchar NOT NULL,
                value varchar NOT NULL, updated_at varchar NOT NULL,
                PRIMARY KEY(scope, "key")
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
                workspace_tab_order text NOT NULL DEFAULT '[]',
                created_at datetime NOT NULL, updated_at datetime NOT NULL
            );
            CREATE TABLE worktracker_provider (
                id char(32) PRIMARY KEY, slug varchar(64) NOT NULL,
                activated bool NOT NULL, supports_unattended bool NOT NULL
            );
            CREATE TABLE worktracker_agentmodel (
                id char(32) PRIMARY KEY, provider_id char(32) NOT NULL,
                name varchar(255) NOT NULL
            );
            CREATE TABLE worktracker_reasoninglevel (
                id char(32) PRIMARY KEY, name varchar(32) NOT NULL
            );
            CREATE TABLE worktracker_agentmodelreasoninglevel (
                id integer PRIMARY KEY AUTOINCREMENT,
                agent_model_id char(32) NOT NULL,
                reasoning_level_id char(32) NOT NULL
            );
            CREATE TABLE worktracker_launchbinding (
                id integer PRIMARY KEY AUTOINCREMENT,
                issue_type_id char(32) NOT NULL, state_id char(32) NOT NULL,
                prompt text NOT NULL, required_skills text NOT NULL,
                stage_skills text NOT NULL DEFAULT '[]',
                profile varchar(255),
                model_id char(32), reasoning_id char(32),
                auto_start bool NOT NULL, subtree_run_enabled bool NOT NULL,
                created_at datetime NOT NULL, updated_at datetime NOT NULL
            );
            CREATE TABLE automation_attempts (
                id text PRIMARY KEY, transition_id text NOT NULL,
                issue_id text NOT NULL, from_state_id text NOT NULL,
                to_state_id text NOT NULL, workflow_revision integer NOT NULL,
                status text NOT NULL, agent text, agent_run_id text, error text,
                error_details text, retryable bool NOT NULL DEFAULT 1,
                dismissed_at text, retry_of_id text, root_attempt_id text,
                delivery_mode text,
                created_at text NOT NULL, updated_at text NOT NULL
            );
            CREATE UNIQUE INDEX uniq_auto_attempt_transition_root
                ON automation_attempts(transition_id) WHERE retry_of_id IS NULL;
            CREATE TABLE agent_terminal_sessions (
                agent_run_id text PRIMARY KEY, tmux_session_name text NOT NULL,
                task_id text NOT NULL, module_id text NOT NULL, project_id text NOT NULL,
                created_at text NOT NULL, terminated_at text, scope text NOT NULL,
                doc_rel_path text, runtime_cleanup_pending bool NOT NULL DEFAULT 0,
                runtime_namespace text, output_identity text,
                output_sequence bigint NOT NULL DEFAULT 0, last_output_at text, agent text
            );
            CREATE TABLE agent_runs (
                id text PRIMARY KEY, scope text NOT NULL, issue_id text,
                host text NOT NULL DEFAULT 'terminal', ended_at text
            );
            CREATE TABLE runs_status_events (
                cursor integer PRIMARY KEY AUTOINCREMENT,
                event_id text NOT NULL UNIQUE, project_id text NOT NULL,
                event_kind text NOT NULL, payload_version integer NOT NULL,
                subject_kind text NOT NULL, subject_id text NOT NULL,
                agent_run_id text, automation_attempt_id text,
                work_item_id text, payload text NOT NULL,
                committed_at text NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO worktracker_project VALUES
                ('{PROJECT}', 'Main', 'MAIN', '', 2, 0, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0);
            INSERT INTO worktracker_state VALUES
                ('{STATE}', '{PROJECT}', 'Implement', 'started', '', 1, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issuetype VALUES
                ('{TYPE}', '{PROJECT}', 'Implementation', 'task', '', 0, '{STATE}', 17, 0,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, workspace_tab_order, created_at, updated_at) VALUES ('{MODULE}', '{PROJECT}', 'module', '{TYPE}', NULL, NULL, NULL, 0,
                 'Module', 1, 0, 'M', '', '[]', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{TASK}', '{PROJECT}', 'task', '{TYPE}', '{MODULE}', '{MODULE}', '{STATE}', 0,
                 'Task', 2, 0, 'N', '', '[]', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_provider VALUES
                ('{CODEX}', 'codex', 1, 1),
                ('{CLAUDE}', 'claude', 1, 1),
                ('{DISABLED}', 'disabled', 0, 1),
                ('{INTERACTIVE}', 'interactive', 1, 0);
            INSERT INTO worktracker_agentmodel VALUES
                ('{GPT}', '{CODEX}', 'gpt-5.6'),
                ('{OPUS}', '{CLAUDE}', 'opus'),
                ('{DISABLED_MODEL}', '{DISABLED}', 'disabled-model'),
                ('{INTERACTIVE_MODEL}', '{INTERACTIVE}', 'interactive-model');
            INSERT INTO worktracker_reasoninglevel VALUES
                ('{HIGH}', 'high'), ('{LOW}', 'low');
            INSERT INTO worktracker_agentmodelreasoninglevel
                (agent_model_id, reasoning_level_id) VALUES
                ('{GPT}', '{HIGH}'), ('{OPUS}', '{LOW}');
            INSERT INTO worktracker_launchbinding
                (issue_type_id, state_id, prompt, required_skills, stage_skills, model_id, reasoning_id,
                 auto_start, subtree_run_enabled, created_at, updated_at)
                VALUES ('{TYPE}', '{STATE}', 'Implement it.', '["tdd"]', '[" tdd ", "grilling", "tdd", ""]', NULL, NULL, 1, 1,
                        CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO app_settings VALUES
                ('host', 'provider_catalog',
                 '{{"global_default":{{"provider":"codex","model":"gpt-5.6","reasoning":"high"}}}}',
                 CURRENT_TIMESTAMP);
            "#
        ))
        .await
        .unwrap();
    writer.close().await.unwrap();
    let database = open_for_commands(&path).await.unwrap();
    // The folder a launch runs in is the Module's typed link, and it is the
    // only thing that decides where a launch may run.
    ticketry_work_management::install_module_links_schema(&database)
        .await
        .unwrap();
    link(&database, &directory.path().display().to_string()).await;
    let resolver = LaunchPolicyResolver::new(database.clone());
    (directory, database, resolver)
}

/// Point the fixture module at one local folder.
async fn link(database: &sea_orm::DatabaseConnection, path: &str) {
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(MODULE, path)
        .await
        .expect("link the fixture module");
}

fn request(scope: CallerScope, key: &str) -> LaunchPolicyRequest {
    LaunchPolicyRequest {
        task_id: TASK.to_owned(),
        destination_state_id: None,
        provider_override: None,
        caller_scope: scope,
        idempotency_key: key.to_owned(),
        handoff: false,
        host: None,
    }
}

/// The same request across a handoff edge. Only delivery changes; every other
/// term of the resolved decision must be identical.
fn handoff_request(scope: CallerScope, key: &str) -> LaunchPolicyRequest {
    LaunchPolicyRequest {
        handoff: true,
        host: None,
        ..request(scope, key)
    }
}

#[tokio::test]
async fn all_doors_share_one_complete_versioned_snapshot() {
    let (directory, _database, resolver) = fixture().await;
    let expected_folder = directory.path().display().to_string();
    for scope in [
        CallerScope::Interactive,
        CallerScope::AutoStart,
        CallerScope::Subtree,
    ] {
        let decision = resolver
            .resolve(request(scope, scope.as_str()))
            .await
            .unwrap();
        assert_eq!(decision.version, 4);
        assert_eq!(decision.policy_identity, "launch-binding:1");
        assert_eq!(decision.policy_version, 17);
        assert_eq!(decision.state_name.as_deref(), Some("Implement"));
        assert_eq!(
            decision.task_id,
            uuid::Uuid::parse_str(TASK).unwrap().to_string()
        );
        assert_eq!(decision.prompt, "Implement it.");
        assert_eq!(decision.required_skills, ["tdd"]);
        assert_eq!(decision.stage_skills, ["tdd", "grilling"]);
        assert_eq!(
            (
                decision.provider.as_str(),
                decision.model.as_deref(),
                decision.reasoning.as_deref()
            ),
            ("codex", Some("gpt-5.6"), Some("high"))
        );
        assert_eq!(
            decision.module_link.module_id,
            uuid::Uuid::parse_str(MODULE).unwrap().to_string()
        );
        assert_eq!(
            decision.module_link.path.as_deref(),
            Some(expected_folder.as_str())
        );
        assert_eq!(decision.caller_scope, scope);
        assert_eq!(decision.idempotency_key, scope.as_str());
    }
}

#[tokio::test]
async fn explicit_provider_never_inherits_another_providers_defaults() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_launchbinding SET model_id = '{OPUS}', reasoning_id = NULL"
        ))
        .await
        .unwrap();

    let decision = resolver
        .resolve(request(CallerScope::Interactive, "explicit"))
        .await
        .unwrap();

    assert_eq!(decision.provider, "claude");
    assert_eq!(decision.model.as_deref(), Some("opus"));
    assert_eq!(decision.reasoning, None);
}

#[tokio::test]
async fn resolution_reads_unattended_capability_from_the_provider_contract() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(
            "UPDATE worktracker_provider SET supports_unattended = 0 WHERE slug = 'codex'",
        )
        .await
        .unwrap();

    let decision = resolver
        .resolve(request(CallerScope::AutoStart, "shared-capability"))
        .await
        .expect("the registered Codex adapter supports unattended launches");

    assert_eq!(decision.provider, "codex");
}

#[tokio::test]
async fn workflow_profile_overrides_and_empty_selection_inherits_the_global_profile() {
    let (_directory, database, resolver) = fixture().await;
    database.execute_unprepared(
        r#"UPDATE app_settings SET value = '{"global_default":{"provider":"codex","profile":"global"}}';
           UPDATE worktracker_launchbinding SET profile = 'workflow', model_id = NULL, reasoning_id = NULL"#,
    ).await.unwrap();
    let workflow = resolver
        .resolve(request(CallerScope::Interactive, "workflow-profile"))
        .await
        .unwrap();
    assert_eq!(workflow.profile.as_deref(), Some("workflow"));

    database
        .execute_unprepared("UPDATE worktracker_launchbinding SET profile = NULL")
        .await
        .unwrap();
    let inherited = resolver
        .resolve(request(CallerScope::Interactive, "global-profile"))
        .await
        .unwrap();
    assert_eq!(inherited.profile.as_deref(), Some("global"));

    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_launchbinding SET model_id = '{GPT}', profile = NULL"
        ))
        .await
        .unwrap();
    let explicit_model = resolver
        .resolve(request(CallerScope::Interactive, "explicit-model"))
        .await
        .unwrap();
    assert_eq!(explicit_model.profile, None);
}

#[tokio::test]
async fn resolution_rejects_every_established_policy_failure_code() {
    let mutations = [
        ("UPDATE worktracker_issue SET state_id = NULL", "launch_context_incomplete"),
        ("UPDATE worktracker_launchbinding SET prompt = '', required_skills = '[]', stage_skills = '[]', model_id = NULL, reasoning_id = NULL", "binding_not_configured"),
        (&format!("UPDATE worktracker_launchbinding SET prompt = '', model_id = '{GPT}'"), "prompt_not_configured"),
        ("UPDATE worktracker_launchbinding SET required_skills = '[\"future\"]'", "invalid_required_skills"),
        ("UPDATE worktracker_launchbinding SET required_skills = '[\"TDD\"]'", "invalid_required_skills"),
        (&format!("UPDATE worktracker_launchbinding SET model_id = '{DISABLED_MODEL}'"), "provider_not_activated"),
        (&format!("UPDATE worktracker_launchbinding SET model_id = '{GPT}', reasoning_id = '{LOW}'"), "unsupported_reasoning"),
    ];
    for (sql, code) in mutations {
        let (_directory, database, resolver) = fixture().await;
        database.execute_unprepared(sql).await.unwrap();
        let error = resolver
            .resolve(request(CallerScope::Interactive, code))
            .await
            .unwrap_err();
        assert_eq!(error.code(), code);
    }

    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_launchbinding SET model_id = '{INTERACTIVE_MODEL}'"
        ))
        .await
        .unwrap();
    let error = resolver
        .resolve(request(CallerScope::AutoStart, "unattended"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "unattended_launch_unsupported");
}

#[tokio::test]
async fn resolution_rejects_every_unusable_linked_module_folder() {
    for case in ["unlinked", "missing", "file"] {
        let (directory, database, resolver) = fixture().await;
        match case {
            "unlinked" => {
                ticketry_work_management::ModuleLinkStore::new(database.clone())
                    .clear(MODULE)
                    .await
                    .unwrap();
            }
            "missing" => {
                link(
                    &database,
                    &directory.path().join("missing").display().to_string(),
                )
                .await;
            }
            "file" => {
                let path = directory.path().join("regular-file");
                std::fs::write(&path, b"not a directory").unwrap();
                link(&database, &path.display().to_string()).await;
            }
            _ => unreachable!(),
        }

        let error = resolver
            .resolve(request(CallerScope::Interactive, case))
            .await
            .unwrap_err();
        assert_eq!(error.code(), "module_folder_unusable", "{case}");
    }
}

/// A folder shape no row may hold is refused where it is written, so a launch
/// never has to resolve one.
#[tokio::test]
async fn a_module_folder_no_row_may_hold_is_refused_at_the_write_boundary() {
    let (_directory, database, _resolver) = fixture().await;
    let store = ticketry_work_management::ModuleLinkStore::new(database.clone());

    for path in ["", "   ", "relative/repository"] {
        let error = store
            .set(MODULE, path)
            .await
            .expect_err("the store refuses a path no folder could be");
        assert_eq!(
            error.code(),
            ticketry_work_management::ModuleLinkErrorCode::InvalidPath
        );
    }
}

/// A launch is refused when the Module carries no typed link. No profile file,
/// profile index, or feature flag takes part in that decision.
#[tokio::test]
async fn resolution_rejects_a_module_with_no_typed_link() {
    let (_directory, database, resolver) = fixture().await;
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .clear(MODULE)
        .await
        .expect("unlink the fixture module");

    let error = resolver
        .resolve(request(CallerScope::Interactive, "no-link"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "module_folder_unusable");
}

#[cfg(unix)]
#[tokio::test]
async fn resolution_rejects_an_inaccessible_linked_module_folder() {
    use std::os::unix::fs::PermissionsExt;

    let (directory, database, resolver) = fixture().await;
    let blocked = directory.path().join("blocked");
    std::fs::create_dir(&blocked).unwrap();
    link(&database, &blocked.display().to_string()).await;
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o600)).unwrap();

    let error = resolver
        .resolve(request(CallerScope::Interactive, "inaccessible"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "module_folder_unusable");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[tokio::test]
async fn unattended_doors_honor_committed_auto_start_and_live_subtree_policy() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(
            "UPDATE worktracker_launchbinding SET auto_start = 0, subtree_run_enabled = 0",
        )
        .await
        .unwrap();
    assert!(resolver
        .resolve(request(CallerScope::AutoStart, "auto"))
        .await
        .is_ok());
    assert_eq!(
        resolver
            .resolve(request(CallerScope::Subtree, "subtree"))
            .await
            .unwrap_err()
            .code(),
        "subtree_run_not_enabled"
    );
    assert!(resolver
        .resolve(request(CallerScope::Interactive, "interactive"))
        .await
        .is_ok());
}

#[tokio::test]
async fn global_default_changes_apply_once_to_the_next_decision() {
    let (_directory, database, resolver) = fixture().await;
    let first = resolver
        .resolve(request(CallerScope::Interactive, "first"))
        .await
        .unwrap();
    database
        .execute_unprepared(
            r#"UPDATE app_settings SET value = '{"global_default":{"provider":"claude","model":"opus","reasoning":"low"}}' WHERE scope = 'host' AND "key" = 'provider_catalog'"#,
        )
        .await
        .unwrap();
    let second = resolver
        .resolve(request(CallerScope::Interactive, "second"))
        .await
        .unwrap();
    assert_eq!(
        (first.provider.as_str(), first.model.as_deref()),
        ("codex", Some("gpt-5.6"))
    );
    assert_eq!(
        (
            second.provider.as_str(),
            second.model.as_deref(),
            second.reasoning.as_deref()
        ),
        ("claude", Some("opus"), Some("low"))
    );
}

#[tokio::test]
async fn compatibility_failure_and_restart_keep_one_pending_identity() {
    let (directory, database, resolver) = fixture().await;
    let decision = resolver
        .resolve(request(CallerScope::Interactive, "request-1"))
        .await
        .unwrap();
    let recorded = record(&database, &decision).await.unwrap();
    let duplicate = record(&database, &decision).await.unwrap();
    assert_eq!(recorded.decision_id, duplicate.decision_id);
    assert_eq!(pending(&database, 10).await.unwrap().len(), 1);
    database.close().await.unwrap();

    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    let pending_decisions = pending(&reopened, 10).await.unwrap();
    assert_eq!(pending_decisions.len(), 1);
    assert_eq!(pending_decisions[0].idempotency_key, "request-1");
    mark_delivered(&reopened, &pending_decisions[0].decision_id)
        .await
        .unwrap();
    assert!(pending(&reopened, 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn auto_start_occurrences_become_decisions_or_recoverable_rejections() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start
            ) VALUES (
                'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                '{STATE}', '{STATE}', 'started', 'started', 1, 17, 1
            ), (
                'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                '{STATE}', '{STATE}', 'started', 'started', 2, 17, 0
            )
            "#
        ))
        .await
        .unwrap();

    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].caller_scope, CallerScope::AutoStart);
    assert_eq!(
        decisions[0].idempotency_key,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    );
    let attempt_count = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM automation_attempts WHERE transition_id = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(attempt_count, 1);
    let all_attempts = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM automation_attempts".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(all_attempts, 1, "inert occurrences create no attempt");

    database
        .execute_unprepared(&format!(
            r#"
            UPDATE worktracker_launchbinding SET auto_start = 0;
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start
            ) VALUES (
                'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                '{STATE}', '{STATE}', 'started', 'started', 2, 17, 1
            );
            "#
        ))
        .await
        .unwrap();
    let immutable = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(immutable.len(), 1);
    assert_eq!(
        immutable[0].idempotency_key,
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    );

    database
        .execute_unprepared(&format!(
            r#"
            UPDATE worktracker_launchbinding SET prompt = '';
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start
            ) VALUES (
                'cccccccccccccccccccccccccccccccc', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                '{STATE}', '{STATE}', 'started', 'started', 3, 17, 1
            );
            "#
        ))
        .await
        .unwrap();
    assert!(prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap()
        .is_empty());
    let row = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT code FROM ticketry_launchpolicyrejection WHERE idempotency_key = 'cccccccccccccccccccccccccccccccc'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<String>("", "code").unwrap(),
        "prompt_not_configured"
    );

    // The rejection is a diagnosis, not a verdict: it is readable against the
    // work item it blocks, and repairing the binding re-queues the occurrence
    // instead of leaving it filtered out forever.
    let rejections = rejections_for_work_item(&database, TASK).await.unwrap();
    assert_eq!(rejections.len(), 1);
    assert_eq!(rejections[0].code, "prompt_not_configured");
    assert!(rejections[0].recoverable);
    assert_eq!(
        rejections[0].occurrence_id,
        "cccccccccccccccccccccccccccccccc"
    );

    database
        .execute_unprepared(
            r#"
            UPDATE worktracker_launchbinding SET prompt = 'Implement it.';
            UPDATE ticketry_launchpolicyrejection
                SET rejected_at = datetime('now', '-1 hour');
            "#,
        )
        .await
        .unwrap();
    let recovered = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(
        recovered[0].idempotency_key,
        "cccccccccccccccccccccccccccccccc"
    );
    assert!(rejections_for_work_item(&database, TASK)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn manual_auto_start_leaves_a_live_agent_alone_except_for_handoffs() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO agent_terminal_sessions
                (agent_run_id, tmux_session_name, task_id, module_id, project_id,
                 created_at, scope, runtime_cleanup_pending, agent)
                VALUES ('live-run', 'live-run', '{TASK}', '{MODULE}', '{PROJECT}',
                        CURRENT_TIMESTAMP, 'task', 0, 'codex');
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start, handoff, origin
            ) VALUES
                ('10101010101010101010101010101010', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 1, 17, 1, 0, 'human'),
                ('20202020202020202020202020202020', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 2, 17, 1, 1, 'human'),
                ('30303030303030303030303030303030', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 3, 17, 1, 0, 'agent');
            "#
        ))
        .await
        .unwrap();

    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(
        decisions
            .iter()
            .map(|decision| decision.idempotency_key.as_str())
            .collect::<Vec<_>>(),
        [
            "20202020202020202020202020202020",
            "30303030303030303030303030303030"
        ]
    );
    let skipped = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT status, error_details FROM automation_attempts WHERE transition_id = '10101010101010101010101010101010'".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(skipped.try_get::<String>("", "status").unwrap(), "skipped");
    assert!(skipped
        .try_get::<String>("", "error_details")
        .unwrap()
        .contains("live_agent_present"));

    database
        .execute_unprepared(&format!(
            r#"
            UPDATE agent_terminal_sessions SET terminated_at = CURRENT_TIMESTAMP;
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start, handoff, origin
            ) VALUES ('40404040404040404040404040404040', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                      '{STATE}', '{STATE}', 'started', 'started', 4, 17, 1, 0, 'human');
            "#
        ))
        .await
        .unwrap();
    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(
        decisions[0].idempotency_key,
        "40404040404040404040404040404040"
    );
}

#[tokio::test]
async fn auto_start_backlog_is_bounded_and_ordered_by_commit_then_identity() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO worktracker_transitionoccurrence (
                occurrence_id, version, issue_id, project_id, issue_type_id,
                from_state_id, to_state_id, from_group, to_group,
                work_item_revision, workflow_revision, destination_auto_start, committed_at
            ) VALUES
                ('ffffffffffffffffffffffffffffffff', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 3, 17, 1, '2026-01-02 00:00:00'),
                ('22222222222222222222222222222222', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 2, 17, 1, '2026-01-01 00:00:00'),
                ('11111111111111111111111111111111', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                 '{STATE}', '{STATE}', 'started', 'started', 1, 17, 1, '2026-01-01 00:00:00');
            "#
        ))
        .await
        .unwrap();

    let first = prepare_pending_auto_starts(&database, &resolver, 2)
        .await
        .unwrap();
    assert_eq!(
        first
            .iter()
            .map(|decision| decision.idempotency_key.as_str())
            .collect::<Vec<_>>(),
        [
            "11111111111111111111111111111111",
            "22222222222222222222222222222222"
        ]
    );
    let second = prepare_pending_auto_starts(&database, &resolver, 2)
        .await
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].idempotency_key,
        "ffffffffffffffffffffffffffffffff"
    );
}

/// The retry command only appends a pending child; the launch it is still owed
/// is a policy decision. That decision must be minted exactly once per retry
/// attempt, must carry the attempt as its idempotency key, and must never be
/// minted for a root attempt the auto-start door already owns.
#[tokio::test]
async fn a_pending_retry_child_becomes_exactly_one_launch_decision() {
    let (_directory, database, resolver) = fixture().await;
    seed_attempts(&database).await;

    let decisions = prepare_pending_retries(&database, &resolver, 10)
        .await
        .unwrap();

    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].caller_scope, CallerScope::Retry);
    assert_eq!(decisions[0].idempotency_key, RETRY_ATTEMPT);
    assert_eq!(
        decisions[0].state_id,
        uuid::Uuid::parse_str(STATE).unwrap().to_string()
    );
    assert_eq!(decisions[0].prompt, "Implement it.");

    // A second pass owes nothing: the recorded decision is what makes the
    // retry launch exactly once, however often the reconciler runs.
    assert!(prepare_pending_retries(&database, &resolver, 10)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(pending(&database, 10).await.unwrap().len(), 1);
}

/// A retry whose configuration is broken is diagnosed, not retired: repairing
/// the configuration re-queues the retry the user already asked for.
#[tokio::test]
async fn a_rejected_retry_is_re_resolved_once_its_configuration_is_repaired() {
    let (_directory, database, resolver) = fixture().await;
    seed_attempts(&database).await;
    database
        .execute_unprepared("UPDATE worktracker_launchbinding SET prompt = ''")
        .await
        .unwrap();

    assert!(prepare_pending_retries(&database, &resolver, 10)
        .await
        .unwrap()
        .is_empty());

    database
        .execute_unprepared(
            r#"
            UPDATE worktracker_launchbinding SET prompt = 'Implement it.';
            UPDATE ticketry_launchpolicyrejection
                SET rejected_at = datetime('now', '-1 hour');
            "#,
        )
        .await
        .unwrap();
    let recovered = prepare_pending_retries(&database, &resolver, 10)
        .await
        .unwrap();

    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].idempotency_key, RETRY_ATTEMPT);
}

/// A user retry of failed typed delivery must target the same live session.
/// Resolving it as a fresh launch would auto-spawn a second agent while the
/// original session still exists.
#[tokio::test]
async fn a_handoff_delivery_retry_preserves_handoff_delivery() {
    let (_directory, database, resolver) = fixture().await;
    seed_attempts(&database).await;
    database
        .execute_unprepared(&format!(
            r#"UPDATE automation_attempts
                SET error_details = '{{"code":"handoff_delivery_failed"}}'
                WHERE id = '{ROOT_ATTEMPT}'"#
        ))
        .await
        .unwrap();

    let decisions = prepare_pending_retries(&database, &resolver, 10)
        .await
        .unwrap();

    let retry = decisions
        .into_iter()
        .find(|decision| decision.idempotency_key == RETRY_ATTEMPT)
        .expect("the retry resolves");
    assert!(retry.handoff);
}

const ROOT_ATTEMPT: &str = "a0000000000000000000000000000001";
const RETRY_ATTEMPT: &str = "a0000000000000000000000000000002";
const PENDING_ROOT_ATTEMPT: &str = "a0000000000000000000000000000003";

/// A failed root with the pending retry child the retry command appends, plus
/// an unrelated pending root the auto-start door owns.
async fn seed_attempts(database: &DatabaseConnection) {
    database
        .execute_unprepared(&format!(
            r#"
            INSERT INTO automation_attempts (
                id, transition_id, issue_id, from_state_id, to_state_id,
                workflow_revision, status, retryable, retry_of_id, root_attempt_id,
                created_at, updated_at
            ) VALUES
                ('{ROOT_ATTEMPT}', 'cccccccccccccccccccccccccccccccc', '{TASK}',
                 '{STATE}', '{STATE}', 17, 'failed', 1, NULL, NULL,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{RETRY_ATTEMPT}', 'cccccccccccccccccccccccccccccccc', '{TASK}',
                 '{STATE}', '{STATE}', 17, 'pending', 1, '{ROOT_ATTEMPT}', '{ROOT_ATTEMPT}',
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{PENDING_ROOT_ATTEMPT}', 'dddddddddddddddddddddddddddddddd', '{TASK}',
                 '{STATE}', '{STATE}', 17, 'pending', 1, NULL, NULL,
                 CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            "#
        ))
        .await
        .unwrap();
}

async fn store_catalog(database: &DatabaseConnection, value: &str) {
    database
        .execute_unprepared(&format!(
            r#"UPDATE app_settings SET value = '{value}' WHERE scope = 'host' AND "key" = 'provider_catalog'"#
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn resolution_reads_the_stored_default_exactly_as_the_catalogue_query_does() {
    let (_directory, database, resolver) = fixture().await;

    // A default carrying a key this build does not understand is no default at
    // all — the resolver must not silently launch on the provider it names.
    store_catalog(
        &database,
        r#"{"global_default":{"provider":"codex","future":true}}"#,
    )
    .await;
    assert_eq!(
        resolver
            .resolve(request(CallerScope::Interactive, "unknown-key"))
            .await
            .unwrap_err()
            .code(),
        "agent_not_configured"
    );

    // An un-normalized provider slug is trimmed before lookup, so the resolver
    // agrees with the catalogue query instead of rejecting every launch.
    store_catalog(&database, r#"{"global_default":{"provider":" codex "}}"#).await;
    let decision = resolver
        .resolve(request(CallerScope::Interactive, "untrimmed"))
        .await
        .unwrap();
    assert_eq!(
        (decision.provider.as_str(), decision.model.as_deref()),
        ("codex", None)
    );
}

#[tokio::test]
async fn an_unresolved_binding_reports_zero_providers_only_when_none_are_active() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(
            "UPDATE worktracker_launchbinding SET model_id = NULL, profile = NULL, reasoning_id = NULL",
        )
        .await
        .unwrap();
    store_catalog(&database, r#"{"global_default":null}"#).await;

    database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 0")
        .await
        .unwrap();
    let error = resolver
        .resolve(request(CallerScope::Interactive, "zero-providers"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "no_activated_providers");
    assert!(error.to_string().starts_with("No activated providers"));

    database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 1 WHERE slug = 'codex'")
        .await
        .unwrap();
    let error = resolver
        .resolve(request(CallerScope::Interactive, "unresolved-binding"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "agent_not_configured");
}

/// A handoff edge decides how the destination is delivered, not what it is.
/// The resolved decision must carry the flag and change nothing else, or the
/// continued session would receive a different destination than a fresh spawn.
#[tokio::test]
async fn a_handoff_request_changes_only_the_delivery_flag() {
    let (directory, _database, resolver) = fixture().await;

    let fresh = resolver
        .resolve(request(CallerScope::AutoStart, "fresh"))
        .await
        .expect("the fresh decision resolves");
    let continued = resolver
        .resolve(handoff_request(CallerScope::AutoStart, "continued"))
        .await
        .expect("the handoff decision resolves");

    assert!(!fresh.handoff);
    assert!(continued.handoff);
    assert_eq!(continued.prompt, fresh.prompt);
    assert_eq!(continued.stage_skills, fresh.stage_skills);
    assert_eq!(continued.required_skills, fresh.required_skills);
    assert_eq!(continued.provider, fresh.provider);
    assert_eq!(continued.model, fresh.model);
    assert_eq!(continued.reasoning, fresh.reasoning);
    assert_eq!(continued.state_id, fresh.state_id);
    assert_eq!(continued.module_link, fresh.module_link);
    drop(directory);
}

#[tokio::test]
async fn unintegrated_run_worktree_appends_merge_and_synthesizes_single_launch_snapshot_only_in_core(
) {
    use sea_orm::{ActiveModelTrait, Schema, Set};
    use ticketry_entities::worktree;
    use ticketry_work_management::StagePipelineStepKind;
    let (directory, database, resolver) = fixture().await;
    database
        .execute(
            &Schema::new(sea_orm::DbBackend::Sqlite).create_table_from_entity(worktree::Entity),
        )
        .await
        .unwrap();
    database.execute_unprepared(&format!("CREATE TABLE worktracker_issuetypetransition (id integer PRIMARY KEY, issue_type_id text, from_state_id text, to_state_id text, agent_allowed bool, handoff bool); INSERT INTO worktracker_issuetypetransition VALUES (1,'{TYPE}','{STATE}','40000000000000000000000000000001',1,0)")).await.unwrap();
    worktree::ActiveModel {
        id: Set("a0000000000000000000000000000000".to_owned()),
        task_id: Set(TASK.to_owned()),
        workspace_slug: Set(None),
        project_id: Set(Some(PROJECT.to_owned())),
        module_id: Set(Some(MODULE.to_owned())),
        ticket_seq: Set(Some(2)),
        repo_root: Set(directory.path().display().to_string()),
        path: Set(directory.path().display().to_string()),
        branch: Set("child".to_owned()),
        base_branch: Set("main".to_owned()),
        base_commit: Set("base-sha".to_owned()),
        status: Set("active".to_owned()),
        ephemeral: Set(true),
        created_at: Set("2026-10-13T00:00:00Z".to_owned()),
        updated_at: Set("2026-10-13T00:00:00Z".to_owned()),
        pull_request_url: Set(None),
    }
    .insert(&database)
    .await
    .unwrap();
    let decision = resolver
        .resolve(request(CallerScope::Subtree, "merge-child"))
        .await
        .unwrap();
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        assert!(decision.pipeline.is_none());
        return;
    }
    let pipeline = decision.pipeline.unwrap();
    assert_eq!(pipeline.steps.len(), 2);
    assert_eq!(pipeline.steps[0].kind, StagePipelineStepKind::Agent);
    assert_eq!(pipeline.steps[0].prompt.as_deref(), Some("Implement it."));
    assert_eq!(pipeline.steps[1].kind, StagePipelineStepKind::Merge);
    database
        .execute_unprepared("DELETE FROM worktracker_issuetypetransition")
        .await
        .unwrap();
    let no_successor = resolver
        .resolve(request(CallerScope::Subtree, "no-successor"))
        .await
        .unwrap()
        .pipeline
        .unwrap();
    assert_eq!(no_successor.steps.len(), 2);
    assert_eq!(no_successor.steps[1].kind, StagePipelineStepKind::Merge);
    assert!(no_successor.success_state_id.is_empty());
    database.execute_unprepared(&format!("INSERT INTO worktracker_issuetypetransition VALUES (1,'{TYPE}','{STATE}','40000000000000000000000000000001',1,0),(2,'{TYPE}','{STATE}','40000000000000000000000000000002',1,0)")).await.unwrap();
    let ambiguous = resolver
        .resolve(request(CallerScope::Subtree, "ambiguous-successor"))
        .await
        .unwrap()
        .pipeline
        .unwrap();
    assert_eq!(ambiguous.steps.len(), 2);
    assert_eq!(ambiguous.steps[1].kind, StagePipelineStepKind::Merge);
    assert!(ambiguous.success_state_id.is_empty());
    database
        .execute_unprepared("UPDATE worktrees SET status='integrated'")
        .await
        .unwrap();
    assert!(resolver
        .resolve(request(CallerScope::Subtree, "after-integration"))
        .await
        .unwrap()
        .pipeline
        .is_none());
    database
        .execute_unprepared("UPDATE worktrees SET status='active', ephemeral=0")
        .await
        .unwrap();
    assert!(resolver
        .resolve(request(CallerScope::Subtree, "pr-worktree"))
        .await
        .unwrap()
        .pipeline
        .is_none());
}

#[tokio::test]
async fn pre_pipeline_version_three_decision_remains_readable_without_a_pipeline() {
    let (_directory, database, resolver) = fixture().await;
    let mut decision = resolver
        .resolve(request(CallerScope::Subtree, "legacy-v3"))
        .await
        .unwrap();
    decision.version = 3;
    decision.pipeline = None;
    let persisted = record(&database, &decision).await.unwrap();
    database.execute_unprepared("UPDATE ticketry_launchpolicydecision SET decision_json=json_remove(decision_json, '$.pipeline') WHERE version=3").await.unwrap();
    assert_eq!(persisted.version, 3);
    assert!(persisted.pipeline.is_none());
    assert!(pending(&database, 128)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.decision_id == persisted.decision_id)
        .unwrap()
        .pipeline
        .is_none());
}
