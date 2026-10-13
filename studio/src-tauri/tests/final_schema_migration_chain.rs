use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use tauri_graphql::TransportApiImpl;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_installation::install_final_schema_migrations;
use ticketry_settings as provider_catalog_migrations;
use ticketry_work_management::open_for_commands;
use ticketry_work_management::{
    install_launch_binding_entry_skill_schema, install_launch_binding_stage_skills_schema,
    install_module_presentation_schema, install_project_onboarding_schema,
    install_workflow_color_schema, install_workspace_tab_order_schema,
    LAUNCH_BINDING_ENTRY_SKILL_MIGRATION_LEDGER_TABLE, MODULE_PRESENTATION_MIGRATION_LEDGER_TABLE,
    PROJECT_ONBOARDING_MIGRATION_LEDGER_TABLE, WORKFLOW_COLOR_MIGRATION_LEDGER_TABLE,
    WORKSPACE_TAB_ORDER_MIGRATION_LEDGER_TABLE,
};

#[path = "final_schema_migration_chain/support.rs"]
mod support;

use support::{
    assert_final, fixture, ledger_creation_order, schema_objects, table_exists, CHAIN_LEDGERS,
};

/// The schema the full chain leaves on the 0043 fixture. Both editions must
/// reach it byte for byte; regenerate it with `TICKETRY_BLESS_FINAL_SCHEMA=1`
/// only when a chain step deliberately changes the schema.
const FINAL_SCHEMA_PATH: &str = "tests/final_schema_migration_chain/final_schema.txt";

/// CODING-2862: core skips only the default-adoption data steps, so it records
/// every checkpoint in the same order as Pocock.
#[tokio::test]
async fn every_edition_records_the_chain_checkpoints_in_chain_order() {
    let (_directory, database) = fixture().await;
    install_final_schema_migrations(&database)
        .await
        .expect("run the full chain");
    assert_eq!(
        ledger_creation_order(&database).await,
        CHAIN_LEDGERS.map(|(table, _)| table.to_owned())
    );
}

/// CODING-2862: every DDL step runs in both editions, so `cargo test` and
/// `cargo test --features edition-core` compare against one recorded schema.
#[tokio::test]
async fn every_edition_reaches_the_same_final_schema() {
    let (_directory, database) = fixture().await;
    install_final_schema_migrations(&database)
        .await
        .expect("run the full chain");
    let observed = schema_objects(&database).await;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(FINAL_SCHEMA_PATH);
    if std::env::var_os("TICKETRY_BLESS_FINAL_SCHEMA").is_some() {
        std::fs::write(&path, &observed).expect("record the final schema");
    }
    let recorded = std::fs::read_to_string(&path).expect("read the recorded final schema");
    assert!(
        observed == recorded,
        "the final schema differs from {FINAL_SCHEMA_PATH}; observed:\n{observed}"
    );
}

#[tokio::test]
async fn full_0044_through_0054_chain_is_lossless_and_reopens() {
    let (directory, database) = fixture().await;
    install_final_schema_migrations(&database)
        .await
        .expect("run the full chain");
    assert_final(&database).await;
    database.close().await.unwrap();

    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .expect("reopen migrated installation");
    install_final_schema_migrations(&reopened)
        .await
        .expect("repeat the full chain");
    assert_final(&reopened).await;
}

#[tokio::test]
async fn stage_skills_backfill_the_trimmed_legacy_entry_skill() {
    let (_directory, database) = fixture().await;
    install_launch_binding_entry_skill_schema(&database)
        .await
        .expect("install the legacy entry-skill column");
    database
        .execute_unprepared(
            "UPDATE worktracker_launchbinding SET entry_skill = '  grill-with-docs  '",
        )
        .await
        .expect("pad the legacy entry skill");

    install_launch_binding_stage_skills_schema(&database)
        .await
        .expect("install stage skills");

    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT stage_skills FROM worktracker_launchbinding".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<serde_json::Value>("", "stage_skills")
            .unwrap(),
        serde_json::json!(["grill-with-docs"])
    );
    let columns = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info('worktracker_launchbinding')".to_owned(),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "name").unwrap())
        .collect::<Vec<_>>();
    assert!(!columns.iter().any(|name| name == "entry_skill"));
}

#[tokio::test]
async fn null_and_blank_entry_skills_backfill_empty_without_copying_required_skills() {
    for legacy in ["NULL", "'   '"] {
        let (_directory, database) = fixture().await;
        install_launch_binding_entry_skill_schema(&database)
            .await
            .expect("install the legacy entry-skill column");
        database
            .execute_unprepared(&format!(
                "UPDATE worktracker_launchbinding SET entry_skill = {legacy}, \
                 required_skills = '[\"required-but-not-selected\"]'"
            ))
            .await
            .expect("set the legacy selection");

        install_launch_binding_stage_skills_schema(&database)
            .await
            .expect("install stage skills");
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT stage_skills FROM worktracker_launchbinding".to_owned(),
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            row.try_get::<serde_json::Value>("", "stage_skills")
                .unwrap(),
            serde_json::json!([])
        );
    }
}

#[tokio::test]
async fn repeating_stage_skills_migration_preserves_explicit_clearing() {
    let (directory, database) = fixture().await;
    install_final_schema_migrations(&database)
        .await
        .expect("install the final schema");
    database
        .execute_unprepared("UPDATE worktracker_launchbinding SET stage_skills = '[]'")
        .await
        .expect("clear the selected stage skills");

    database.close().await.unwrap();
    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .expect("reopen the edited installation");
    install_final_schema_migrations(&reopened)
        .await
        .expect("repeat the final schema migration after restart");

    let row = reopened
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT stage_skills FROM worktracker_launchbinding".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<serde_json::Value>("", "stage_skills")
            .unwrap(),
        serde_json::json!([])
    );
}

#[tokio::test]
async fn editing_an_upgraded_selection_survives_restart_without_legacy_rebackfill() {
    let (directory, database) = fixture().await;
    install_launch_binding_entry_skill_schema(&database)
        .await
        .expect("install the legacy scalar");
    database
        .execute_unprepared("UPDATE worktracker_launchbinding SET entry_skill = 'to-spec'")
        .await
        .expect("seed the legacy selection");
    install_launch_binding_stage_skills_schema(&database)
        .await
        .expect("upgrade to the list contract");
    database
        .execute_unprepared(
            "UPDATE worktracker_launchbinding SET stage_skills = '[\"edited skill\",\"tdd\"]'",
        )
        .await
        .expect("edit the upgraded selection");
    database.close().await.unwrap();

    let reopened = open_for_commands(&directory.path().join("state.db"))
        .await
        .expect("reopen the edited installation");
    install_final_schema_migrations(&reopened)
        .await
        .expect("repeat migrations after restart");
    let row = reopened
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT stage_skills FROM worktracker_launchbinding".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.try_get::<serde_json::Value>("", "stage_skills")
            .unwrap(),
        serde_json::json!(["edited skill", "tdd"])
    );
}

#[tokio::test]
async fn partial_prior_completion_resumes_without_replaying_completed_steps() {
    let (_directory, database) = fixture().await;
    provider_catalog_migrations::install_codex_5_6(&database)
        .await
        .unwrap();
    install_project_onboarding_schema(&database).await.unwrap();
    install_final_schema_migrations(&database)
        .await
        .expect("resume the remaining chain");
    assert_final(&database).await;
}

#[tokio::test]
async fn final_schema_adds_handoff_to_workflow_edges_defaulting_off() {
    let (_directory, database) = fixture().await;
    install_final_schema_migrations(&database)
        .await
        .expect("run the full chain");

    let handoff = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info(worktracker_issuetypetransition)".to_owned(),
        ))
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.try_get::<String>("", "name").unwrap() == "handoff")
        .expect("handoff column");

    assert_eq!(handoff.try_get::<i64>("", "notnull").unwrap(), 1);
    assert_eq!(handoff.try_get::<String>("", "dflt_value").unwrap(), "0");
}

#[tokio::test]
async fn a_pre_chain_snapshot_restores_and_migrates_to_the_same_leaf() {
    let (source_directory, source) = fixture().await;
    source.close().await.unwrap();
    let restored_directory = tempfile::tempdir().expect("create restore directory");
    std::fs::copy(
        source_directory.path().join("state.db"),
        restored_directory.path().join("state.db"),
    )
    .expect("restore the pre-chain snapshot");

    for path in [source_directory.path(), restored_directory.path()] {
        let database = open_for_commands(&path.join("state.db"))
            .await
            .expect("open snapshot copy");
        install_final_schema_migrations(&database)
            .await
            .expect("migrate snapshot copy");
        assert_final(&database).await;
    }
}

#[tokio::test]
async fn every_data_copy_uses_only_the_supplied_database() {
    let (_supplied_directory, supplied) = fixture().await;
    let (_other_directory, other) = fixture().await;

    install_final_schema_migrations(&supplied)
        .await
        .expect("migrate supplied database");
    assert_final(&supplied).await;

    assert!(table_exists(&other, "worktracker_workspace").await);
    assert!(!table_exists(&other, "worktracker_modulepresentation").await);
    let binding_columns = other
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info(worktracker_launchbinding)".to_owned(),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "name").unwrap())
        .collect::<Vec<_>>();
    assert!(!binding_columns.iter().any(|name| name == "entry_skill"));
    let migrated_models = other
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM worktracker_agentmodel
             WHERE name LIKE 'gpt-5.6-%' OR name='gpt-5.3-codex-spark'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(migrated_models, 0);
}

#[tokio::test]
async fn fresh_production_entry_reaches_the_final_leaf() {
    let directory = tempfile::tempdir().expect("create empty installation");
    let api = TransportApiImpl::new();
    let adopted = adopt_worktracker_and_install(
        &directory.path().join("rust-core.sqlite3"),
        directory.path(),
        &api,
        InstallationOwnership::Owned,
    )
    .await
    .expect("run the fresh production entry");
    let database = adopted.runtime.commands();
    install_final_schema_migrations(database)
        .await
        .expect("repeat the production chain");
    assert_eq!(
        ticketry_installation::ORDERED_MIGRATION_IDS.last(),
        Some(&"0069_stage_pipeline_merge_recovery")
    );
    for table in [
        "worktracker_sprint",
        "worktracker_sprint_goal",
        "worktracker_sprint_suggestion",
    ] {
        assert!(table_exists(database, table).await, "missing {table}");
    }
    let leaf = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT migration_id FROM ticketry_stage_pipeline_migrations WHERE migration_id='0069_stage_pipeline_merge_recovery'".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        leaf.try_get::<String>("", "migration_id").unwrap(),
        "0069_stage_pipeline_merge_recovery"
    );
    assert!(!table_exists(database, "worktracker_workspace").await);
    assert!(table_exists(database, "worktracker_modulepresentation").await);
    assert!(table_exists(database, "module_links").await);
    assert!(database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA foreign_key_check".to_owned(),
        ))
        .await
        .unwrap()
        .is_empty());
}

async fn run_step(database: &DatabaseConnection, step: usize) -> sea_orm::DbErr {
    let result = match step {
        0 => provider_catalog_migrations::install_codex_5_6(database).await,
        1 => install_project_onboarding_schema(database).await,
        2 => install_launch_binding_entry_skill_schema(database).await,
        3 => install_workflow_color_schema(database).await,
        4 => install_workspace_tab_order_schema(database).await,
        5 => install_module_presentation_schema(database).await,
        6 => provider_catalog_migrations::install_codex_spark(database).await,
        _ => unreachable!(),
    };
    result.expect_err("the injected step fault must stop the migration")
}

async fn complete_before(database: &DatabaseConnection, stop: usize) {
    if stop > 0 {
        provider_catalog_migrations::install_codex_5_6(database)
            .await
            .unwrap();
    }
    if stop > 1 {
        install_project_onboarding_schema(database).await.unwrap();
    }
    if stop > 2 {
        install_launch_binding_entry_skill_schema(database)
            .await
            .unwrap();
    }
    if stop > 3 {
        install_workflow_color_schema(database).await.unwrap();
    }
    if stop > 4 {
        install_workspace_tab_order_schema(database).await.unwrap();
    }
    if stop > 5 {
        install_module_presentation_schema(database).await.unwrap();
    }
}

#[tokio::test]
async fn every_step_rolls_back_an_injected_failure_and_then_resumes() {
    let faults = [
        (
            "CREATE TRIGGER fail_step BEFORE INSERT ON worktracker_agentmodel WHEN NEW.name LIKE 'gpt-5.6-%' BEGIN SELECT RAISE(ABORT,'0044'); END",
            "DROP TRIGGER fail_step",
            provider_catalog_migrations::CODEX_5_6_LEDGER,
        ),
        (
            "CREATE TRIGGER fail_step BEFORE UPDATE ON worktracker_project BEGIN SELECT RAISE(ABORT,'0045'); END",
            "DROP TRIGGER fail_step",
            PROJECT_ONBOARDING_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_launch_binding_entry_skill_migration AS SELECT 1",
            "DROP VIEW ticketry_launch_binding_entry_skill_migration",
            LAUNCH_BINDING_ENTRY_SKILL_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_workflow_color_migration AS SELECT 1",
            "DROP VIEW ticketry_workflow_color_migration",
            WORKFLOW_COLOR_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_workspace_tab_order_migration AS SELECT 1",
            "DROP VIEW ticketry_workspace_tab_order_migration",
            WORKSPACE_TAB_ORDER_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW worktracker_modulepresentation AS SELECT 1",
            "DROP VIEW worktracker_modulepresentation",
            MODULE_PRESENTATION_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE TRIGGER fail_step BEFORE INSERT ON worktracker_agentmodel WHEN NEW.name='gpt-5.3-codex-spark' BEGIN SELECT RAISE(ABORT,'0051'); END",
            "DROP TRIGGER fail_step",
            provider_catalog_migrations::CODEX_SPARK_LEDGER,
        ),
    ];

    for (step, (inject, clear, ledger)) in faults.into_iter().enumerate() {
        let (_directory, database) = fixture().await;
        complete_before(&database, step).await;
        database.execute_unprepared(inject).await.unwrap();
        let error = run_step(&database, step).await;
        assert!(!error.to_string().is_empty(), "step {step}");
        assert!(!table_exists(&database, ledger).await, "step {step}");
        database.execute_unprepared(clear).await.unwrap();
        install_final_schema_migrations(&database)
            .await
            .unwrap_or_else(|error| panic!("step {step} did not resume: {error}"));
        assert_final(&database).await;
    }
}

#[tokio::test]
async fn sprint_schema_keeps_existing_issues_in_backlog_and_enforces_planning_indexes() {
    let (_directory, database) = fixture().await;
    install_final_schema_migrations(&database).await.unwrap();
    let assigned = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM worktracker_issue WHERE sprint_id IS NOT NULL"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(assigned.try_get::<i64>("", "count").unwrap(), 0);
    for (id, status) in [("s1", "active"), ("s2", "planned")] {
        database
            .execute_unprepared(&format!(
                "INSERT INTO worktracker_sprint
            (id, project_id, name, status, rank, created_at, updated_at)
            VALUES ('{id}', '{}', 'Sprint', '{status}', '{id}', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
                "00000000000000000000000000001001"
            ))
            .await
            .unwrap();
    }
    assert!(database
        .execute_unprepared("UPDATE worktracker_sprint SET status='active' WHERE id='s2'")
        .await
        .is_err());
    database
        .execute_unprepared(
            "INSERT INTO worktracker_sprint_goal (id,sprint_id,position,text,created_at,updated_at)
        VALUES ('g1','s1',1,'Ship',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
        )
        .await
        .unwrap();
    assert!(database
        .execute_unprepared(
            "INSERT INTO worktracker_sprint_goal (id,sprint_id,position,text,created_at,updated_at)
        VALUES ('g2','s1',1,'Duplicate',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)"
        )
        .await
        .is_err());
    let columns = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info(worktracker_sprint)".to_owned(),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "name").unwrap())
        .collect::<Vec<_>>();
    for excluded in ["goal", "start_date", "end_date"] {
        assert!(!columns.iter().any(|name| name == excluded));
    }
    for required in ["suggestion_run_id", "goals_revised_at"] {
        assert!(columns.iter().any(|name| name == required));
    }
}
