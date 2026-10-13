use sea_orm::{ConnectionTrait, Database, EntityTrait, PaginatorTrait};
use ticketry_entities::{issue_type, launch_binding};
use ticketry_work_management::launch_bindings;
use ticketry_work_management::open_for_commands;
use ticketry_work_management::{
    delete_launch_binding, patch_launch_binding, PatchLaunchBinding, PatchValue, RevisionedState,
};

const PROJECT: &str = "10000000000000000000000000000000";
const FOREIGN_PROJECT: &str = "10000000000000000000000000000001";
const STORY: &str = "30000000000000000000000000000001";
const BUILD: &str = "40000000000000000000000000000001";
const REVIEW: &str = "40000000000000000000000000000002";
const FOREIGN_STATE: &str = "40000000000000000000000000000003";
const CODEX: &str = "50000000000000000000000000000001";
const DISABLED: &str = "50000000000000000000000000000002";
const INTERACTIVE: &str = "50000000000000000000000000000003";
const GPT: &str = "60000000000000000000000000000001";
const DISABLED_MODEL: &str = "60000000000000000000000000000002";
const INTERACTIVE_MODEL: &str = "60000000000000000000000000000003";
const HIGH: &str = "70000000000000000000000000000001";
const LOW: &str = "70000000000000000000000000000002";

async fn fixture() -> (tempfile::TempDir, sea_orm::DatabaseConnection) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.db");
    let writer = Database::connect(format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .unwrap();
    writer
        .execute_unprepared(&format!(
            r#"
            PRAGMA journal_mode=WAL;
            PRAGMA foreign_keys=ON;
            CREATE TABLE app_settings (
                scope varchar NOT NULL, "key" varchar NOT NULL,
                value varchar NOT NULL, updated_at varchar NOT NULL,
                PRIMARY KEY (scope, "key")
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
            CREATE TABLE worktracker_provider (
                id char(32) PRIMARY KEY, slug varchar(64) NOT NULL UNIQUE,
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
                agent_model_id char(32) NOT NULL, reasoning_level_id char(32) NOT NULL,
                UNIQUE(agent_model_id, reasoning_level_id)
            );
            CREATE TABLE worktracker_launchbinding (
                id integer PRIMARY KEY AUTOINCREMENT, issue_type_id char(32) NOT NULL,
                state_id char(32) NOT NULL, prompt text NOT NULL,
                required_skills text NOT NULL,
                stage_skills text NOT NULL DEFAULT '[]',
                profile varchar(255),
                model_id char(32), reasoning_id char(32),
                auto_start bool NOT NULL, subtree_run_enabled bool NOT NULL,
                created_at datetime NOT NULL, updated_at datetime NOT NULL,
                UNIQUE(issue_type_id, state_id)
            );
            INSERT INTO worktracker_project VALUES
                ('{PROJECT}', 'Main', 'MAIN', '', 0, 0, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0),
                ('{FOREIGN_PROJECT}', 'Foreign', 'FOR', '', 0, 0, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0);
            INSERT INTO worktracker_state VALUES
                ('{BUILD}', '{PROJECT}', 'Build', 'started', '', 0, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{REVIEW}', '{PROJECT}', 'Review', 'started', '', 1, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                ('{FOREIGN_STATE}', '{FOREIGN_PROJECT}', 'Foreign', 'started', '', 0, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_issuetype VALUES
                ('{STORY}', '{PROJECT}', 'Story', 'task', '', 0, '{BUILD}', 1, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
            INSERT INTO worktracker_provider VALUES
                ('{CODEX}', 'codex', 1, 1),
                ('{DISABLED}', 'disabled', 0, 1),
                ('{INTERACTIVE}', 'interactive', 1, 0);
            INSERT INTO worktracker_agentmodel VALUES
                ('{GPT}', '{CODEX}', 'gpt-5.6'),
                ('{DISABLED_MODEL}', '{DISABLED}', 'disabled-model'),
                ('{INTERACTIVE_MODEL}', '{INTERACTIVE}', 'interactive-model');
            INSERT INTO worktracker_reasoninglevel VALUES
                ('{HIGH}', 'high'), ('{LOW}', 'low');
            INSERT INTO worktracker_agentmodelreasoninglevel
                (agent_model_id, reasoning_level_id) VALUES ('{GPT}', '{HIGH}');
            INSERT INTO app_settings VALUES
                ('host', 'provider_catalog',
                 '{{"codex_profiles":["careful","fast"],"global_default":{{"provider":"codex","model":"gpt-5.6","reasoning":"high"}}}}',
                 CURRENT_TIMESTAMP);
            "#
        ))
        .await
        .unwrap();
    drop(writer);
    let database = open_for_commands(&path).await.unwrap();
    (directory, database)
}

fn patch(state_id: &str) -> PatchLaunchBinding {
    PatchLaunchBinding {
        issue_type_id: STORY.to_owned(),
        state_id: state_id.to_owned(),
        workflow_revision: 1,
        prompt: PatchValue::Value("Implement it.".to_owned()),
        required_skills: PatchValue::Value(vec!["tdd".to_owned()]),
        stage_skills: PatchValue::Value(vec!["tdd".to_owned()]),
        pipeline: PatchValue::Unset,
        profile: PatchValue::Unset,
        model_id: PatchValue::Value(GPT.to_owned()),
        reasoning_id: PatchValue::Value(HIGH.to_owned()),
        auto_start: PatchValue::Value(true),
        subtree_run_enabled: PatchValue::Value(true),
    }
}

async fn assert_no_effect(database: &sea_orm::DatabaseConnection) {
    assert_eq!(
        launch_binding::Entity::find()
            .count(database)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        issue_type::Entity::find_by_id(STORY)
            .one(database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        1
    );
}

#[tokio::test]
async fn binding_create_normalizes_and_round_trips_the_complete_policy() {
    let (_directory, database) = fixture().await;
    let id = patch_launch_binding(&database, patch(BUILD)).await.unwrap();
    let rows = launch_bindings(&database, PROJECT).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].required_skills.0, ["tdd"]);
    assert_eq!(rows[0].stage_skills.0, ["tdd"]);
    assert_eq!(
        rows[0].model.as_deref(),
        Some("60000000-0000-0000-0000-000000000001")
    );
    assert_eq!(
        rows[0].reasoning.as_deref(),
        Some("70000000-0000-0000-0000-000000000001")
    );
    assert!(rows[0].auto_start && rows[0].subtree_run_enabled);
    assert_eq!(
        issue_type::Entity::find_by_id(STORY)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        2
    );

    let mut update = patch(BUILD);
    update.workflow_revision = 2;
    update.prompt = PatchValue::Value("Implement the revised policy.".to_owned());
    assert_eq!(patch_launch_binding(&database, update).await.unwrap(), id);
    assert_eq!(
        launch_binding::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        launch_binding::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .prompt,
        "Implement the revised policy."
    );
    assert_eq!(
        issue_type::Entity::find_by_id(STORY)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        3
    );
}

#[tokio::test]
async fn binding_profile_round_trips_and_rejects_model_combinations() {
    let (_directory, database) = fixture().await;
    let mut input = patch(BUILD);
    input.profile = PatchValue::Value("careful".to_owned());
    input.model_id = PatchValue::Null;
    input.reasoning_id = PatchValue::Null;
    let id = patch_launch_binding(&database, input).await.unwrap();
    assert_eq!(
        launch_binding::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .profile
            .as_deref(),
        Some("careful")
    );

    let mut invalid = patch(REVIEW);
    invalid.workflow_revision = 2;
    invalid.profile = PatchValue::Value("fast".to_owned());
    let error = patch_launch_binding(&database, invalid).await.unwrap_err();
    assert_eq!(error.code(), "profile_conflicts_with_model");

    let mut unregistered = patch(REVIEW);
    unregistered.workflow_revision = 2;
    unregistered.profile = PatchValue::Value("missing".to_owned());
    unregistered.model_id = PatchValue::Null;
    unregistered.reasoning_id = PatchValue::Null;
    let error = patch_launch_binding(&database, unregistered)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "profile_not_registered");
}

#[tokio::test]
async fn binding_profile_is_trimmed_and_blank_clears_it() {
    let (_directory, database) = fixture().await;
    let mut padded = patch(BUILD);
    padded.profile = PatchValue::Value("  careful  ".to_owned());
    padded.model_id = PatchValue::Null;
    padded.reasoning_id = PatchValue::Null;
    let id = patch_launch_binding(&database, padded).await.unwrap();
    assert_eq!(
        launch_binding::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .profile
            .as_deref(),
        Some("careful")
    );

    let mut blank = patch(BUILD);
    blank.workflow_revision = 2;
    blank.profile = PatchValue::Value("  ".to_owned());
    blank.model_id = PatchValue::Null;
    blank.reasoning_id = PatchValue::Null;
    patch_launch_binding(&database, blank).await.unwrap();
    assert_eq!(
        launch_binding::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .profile,
        None
    );
}

#[tokio::test]
async fn profile_only_automation_is_validated_against_codex() {
    let (_directory, database) = fixture().await;
    // No global default at all: the binding's own Codex profile must supply the
    // provider the automation checks run against.
    database
        .execute_unprepared(
            r#"UPDATE app_settings
               SET value = '{"codex_profiles":["careful","fast"],"global_default":null}'"#,
        )
        .await
        .unwrap();
    let mut input = patch(BUILD);
    input.profile = PatchValue::Value("careful".to_owned());
    input.model_id = PatchValue::Null;
    input.reasoning_id = PatchValue::Null;
    patch_launch_binding(&database, input)
        .await
        .expect("a profile-only binding launches as Codex");

    let (_directory, database) = fixture().await;
    database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 0 WHERE slug = 'codex'")
        .await
        .unwrap();
    let mut deactivated = patch(BUILD);
    deactivated.profile = PatchValue::Value("careful".to_owned());
    deactivated.model_id = PatchValue::Null;
    deactivated.reasoning_id = PatchValue::Null;
    let error = patch_launch_binding(&database, deactivated)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "provider_not_activated");
    assert_no_effect(&database).await;
}

#[tokio::test]
async fn automation_capability_comes_from_the_provider_contract() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(
            "UPDATE worktracker_provider SET supports_unattended = 0 WHERE slug = 'codex'",
        )
        .await
        .unwrap();

    patch_launch_binding(&database, patch(BUILD))
        .await
        .expect("the registered Codex adapter supports unattended launches");
}

#[tokio::test]
async fn binding_clears_stage_skills_without_clearing_required_skills() {
    let (_directory, database) = fixture().await;
    let id = patch_launch_binding(&database, patch(BUILD)).await.unwrap();
    let mut clear = patch(BUILD);
    clear.workflow_revision = 2;
    clear.prompt = PatchValue::Unset;
    clear.required_skills = PatchValue::Unset;
    clear.stage_skills = PatchValue::Null;
    clear.model_id = PatchValue::Unset;
    clear.reasoning_id = PatchValue::Unset;
    clear.auto_start = PatchValue::Unset;
    clear.subtree_run_enabled = PatchValue::Unset;

    assert_eq!(patch_launch_binding(&database, clear).await.unwrap(), id);
    let row = launch_binding::Entity::find_by_id(id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.required_skills, serde_json::json!(["tdd"]));
    assert_eq!(row.stage_skills, serde_json::json!([]));
}

#[tokio::test]
async fn stage_skills_normalize_round_trip_and_remain_separate_from_required_skills() {
    let (_directory, database) = fixture().await;
    let mut input = patch(BUILD);
    input.required_skills = PatchValue::Value(vec!["tdd".to_owned()]);
    input.stage_skills = PatchValue::Value(vec![
        "  future-skill  ".to_owned(),
        "".to_owned(),
        "Future-Skill".to_owned(),
        "future-skill".to_owned(),
    ]);

    let id = patch_launch_binding(&database, input).await.unwrap();
    let row = launch_binding::Entity::find_by_id(id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.stage_skills,
        serde_json::json!(["future-skill", "Future-Skill"])
    );
    assert_eq!(row.required_skills, serde_json::json!(["tdd"]));

    let projected = launch_bindings(&database, PROJECT).await.unwrap();
    assert_eq!(
        projected[0].stage_skills.0,
        ["future-skill", "Future-Skill"]
    );
}

#[tokio::test]
async fn stage_skill_patch_preserves_omission_and_clears_null() {
    let (_directory, database) = fixture().await;
    let mut create = patch(BUILD);
    create.stage_skills = PatchValue::Value(vec!["one".to_owned(), "two".to_owned()]);
    let id = patch_launch_binding(&database, create).await.unwrap();

    let mut preserve = patch(BUILD);
    preserve.workflow_revision = 2;
    preserve.stage_skills = PatchValue::Unset;
    preserve.prompt = PatchValue::Value("Changed.".to_owned());
    patch_launch_binding(&database, preserve).await.unwrap();
    assert_eq!(
        launch_binding::Entity::find_by_id(id)
            .one(&database)
            .await
            .unwrap()
            .unwrap()
            .stage_skills,
        serde_json::json!(["one", "two"])
    );

    let mut clear = patch(BUILD);
    clear.workflow_revision = 3;
    clear.stage_skills = PatchValue::Null;
    patch_launch_binding(&database, clear).await.unwrap();
    let row = launch_binding::Entity::find_by_id(id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.stage_skills, serde_json::json!([]));
}

#[tokio::test]
async fn invalid_candidates_reject_without_a_row_or_revision_change() {
    for invalid in 0..9 {
        let (_directory, database) = fixture().await;
        let mut candidate = patch(BUILD);
        match invalid {
            0 => candidate.state_id = FOREIGN_STATE.to_owned(),
            1 => {
                candidate.model_id =
                    PatchValue::Value("ffffffffffffffffffffffffffffffff".to_owned())
            }
            2 => candidate.model_id = PatchValue::Value(DISABLED_MODEL.to_owned()),
            3 => candidate.reasoning_id = PatchValue::Value(LOW.to_owned()),
            4 => candidate.model_id = PatchValue::Null,
            5 => candidate.required_skills = PatchValue::Value(vec!["future".to_owned()]),
            6 => {
                candidate.required_skills =
                    PatchValue::Value(vec!["tdd".to_owned(), "tdd".to_owned()])
            }
            7 => candidate.prompt = PatchValue::Value(String::new()),
            8 => candidate.model_id = PatchValue::Value(INTERACTIVE_MODEL.to_owned()),
            _ => unreachable!(),
        }
        patch_launch_binding(&database, candidate)
            .await
            .expect_err("invalid launch policy must be rejected");
        assert_no_effect(&database).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_updates_have_one_revision_winner() {
    let (_directory, database) = fixture().await;
    let writes = [BUILD, REVIEW].map(|state_id| {
        let database = database.clone();
        tokio::spawn(async move { patch_launch_binding(&database, patch(state_id)).await })
    });
    let [first, second] = writes;
    let (first, second) = tokio::join!(first, second);
    let results = vec![first.unwrap(), second.unwrap()];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .next()
            .unwrap()
            .code(),
        "stale_revision"
    );
    assert_eq!(
        launch_binding::Entity::find()
            .count(&database)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn clear_survives_restart_and_atomically_advances_revision() {
    let (directory, database) = fixture().await;
    patch_launch_binding(&database, patch(BUILD)).await.unwrap();
    database.close().await.unwrap();
    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    assert_eq!(
        launch_binding::Entity::find()
            .count(&reopened)
            .await
            .unwrap(),
        1
    );
    delete_launch_binding(
        &reopened,
        RevisionedState {
            issue_type_id: STORY.to_owned(),
            state_id: BUILD.to_owned(),
            workflow_revision: 2,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        launch_binding::Entity::find()
            .count(&reopened)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        issue_type::Entity::find_by_id(STORY)
            .one(&reopened)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision,
        3
    );
}

#[tokio::test]
async fn authored_pipeline_refuses_the_system_owned_merge_kind_without_effect() {
    let (_directory, database) = fixture().await;
    let mut input = patch(BUILD);
    input.pipeline = PatchValue::Value(serde_json::json!({
        "version": 1, "success_state_id": REVIEW,
        "steps": [{"id":"10000000-0000-0000-0000-000000000001", "kind":"merge", "name":"Merge"}]
    }));
    let error = patch_launch_binding(&database, input).await.unwrap_err();
    assert_eq!(error.code(), "reserved_pipeline_step_kind");
    assert_no_effect(&database).await;
}

fn authored_pipeline() -> serde_json::Value {
    serde_json::json!({"version":1, "success_state_id": REVIEW,
        "steps":[{"kind":"agent", "name":"Build", "prompt":"Implement."},
            {"kind":"shell", "name":"Check", "command":"true", "timeout_seconds":10}]})
}

#[tokio::test]
async fn pipeline_binding_round_trips_preserves_omission_and_clears_explicit_null() {
    let (_directory, database) = fixture().await;
    let mut input = patch(BUILD);
    input.pipeline = PatchValue::Value(authored_pipeline());
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        assert_eq!(
            patch_launch_binding(&database, input)
                .await
                .unwrap_err()
                .code(),
            "edition_feature_unavailable"
        );
        assert_no_effect(&database).await;
        return;
    }
    database.execute_unprepared(&format!("CREATE TABLE worktracker_issuetypetransition (id integer PRIMARY KEY, issue_type_id text, from_state_id text, to_state_id text, agent_allowed bool, handoff bool); INSERT INTO worktracker_issuetypetransition VALUES (1,'{STORY}','{BUILD}','{REVIEW}',1,0)")).await.unwrap();
    patch_launch_binding(&database, input).await.unwrap();
    let first = launch_bindings(&database, PROJECT)
        .await
        .unwrap()
        .remove(0)
        .pipeline
        .unwrap();
    assert_eq!(first["steps"][1]["command"], "true");
    let mut preserve = patch(BUILD);
    preserve.workflow_revision = 2;
    preserve.prompt = PatchValue::Value("Changed stage preamble.".to_owned());
    preserve.pipeline = PatchValue::Unset;
    patch_launch_binding(&database, preserve).await.unwrap();
    assert_eq!(
        launch_bindings(&database, PROJECT).await.unwrap()[0]
            .pipeline
            .as_ref(),
        Some(&first)
    );
    let mut clear = patch(BUILD);
    clear.workflow_revision = 3;
    clear.pipeline = PatchValue::Null;
    patch_launch_binding(&database, clear).await.unwrap();
    assert!(launch_bindings(&database, PROJECT).await.unwrap()[0]
        .pipeline
        .is_none());
}

#[tokio::test]
async fn pipeline_binding_requires_an_agent_allowed_success_edge() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let (_directory, database) = fixture().await;
    database.execute_unprepared(&format!("CREATE TABLE worktracker_issuetypetransition (id integer PRIMARY KEY, issue_type_id text, from_state_id text, to_state_id text, agent_allowed bool, handoff bool); INSERT INTO worktracker_issuetypetransition VALUES (1,'{STORY}','{BUILD}','{REVIEW}',0,0)")).await.unwrap();
    let mut input = patch(BUILD);
    input.pipeline = PatchValue::Value(authored_pipeline());
    let error = patch_launch_binding(&database, input).await.unwrap_err();
    assert_eq!(error.code(), "field_validation");
    assert!(error
        .to_string()
        .contains("agent-allowed outgoing workflow edge"));
    assert_no_effect(&database).await;
}
