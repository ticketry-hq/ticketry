use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use tauri_graphql::TransportApiImpl;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_installation::install_final_schema_migrations;
use ticketry_settings as provider_catalog_migrations;
use ticketry_work_management::open_for_commands;

#[path = "final_schema_migration_chain/runs_rebuild_triggers.rs"]
mod runs_rebuild_triggers;
#[path = "final_schema_migration_chain/support.rs"]
mod support;

use support::{assert_final, fixture, table_exists};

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
    ticketry_work_management::install_launch_binding_entry_skill_schema(&database)
        .await
        .expect("install the legacy entry-skill column");
    database
        .execute_unprepared(
            "UPDATE worktracker_launchbinding SET entry_skill = '  grill-with-docs  '",
        )
        .await
        .expect("pad the legacy entry skill");

    ticketry_work_management::install_launch_binding_stage_skills_schema(&database)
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
        ticketry_work_management::install_launch_binding_entry_skill_schema(&database)
            .await
            .expect("install the legacy entry-skill column");
        database
            .execute_unprepared(&format!(
                "UPDATE worktracker_launchbinding SET entry_skill = {legacy}, \
                 required_skills = '[\"required-but-not-selected\"]'"
            ))
            .await
            .expect("set the legacy selection");

        ticketry_work_management::install_launch_binding_stage_skills_schema(&database)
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
    ticketry_work_management::install_launch_binding_entry_skill_schema(&database)
        .await
        .expect("install the legacy scalar");
    database
        .execute_unprepared("UPDATE worktracker_launchbinding SET entry_skill = 'to-spec'")
        .await
        .expect("seed the legacy selection");
    ticketry_work_management::install_launch_binding_stage_skills_schema(&database)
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
    provider_catalog_migrations::install_provider_catalog_migration(
        &database,
        support::catalog_step(44),
    )
    .await
    .unwrap();
    ticketry_work_management::install_project_onboarding_schema(&database)
        .await
        .unwrap();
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
    support::sprint_acceptance::assert_sprint_history(
        &ticketry_installation::ORDERED_MIGRATION_IDS,
    );
    support::sprint_acceptance::assert_sprint_schema_and_ledger(database).await;
    runs_rebuild_triggers::assert_sprint_suggestion_cleanup_survives_runs_adoption(database).await;
    support::sprint_acceptance::assert_chain_order(
        &ticketry_installation::ORDERED_MIGRATION_IDS,
        &[
            ticketry_work_management::SPRINT_MIGRATION_MIGRATION_ID,
            ticketry_work_management::SPRINT_RANK_MIGRATION_MIGRATION_ID,
            ticketry_agent_execution::RECOVERY_MIGRATION_ID,
            ticketry_work_management::SPRINT_SUGGESTION_PROVENANCE_MIGRATION_ID,
        ],
    );
    for migration in provider_catalog_migrations::provider_catalog_migrations().unwrap() {
        let ledger = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                format!("SELECT migration_id FROM {}", migration.ledger_table()),
            ))
            .await
            .unwrap()
            .expect("catalog step reached its ledger");
        assert_eq!(
            ledger.try_get::<String>("", "migration_id").unwrap(),
            migration.migration_id()
        );
    }
    let migrations = &ticketry_installation::ORDERED_MIGRATION_IDS;
    assert!(migrations.windows(2).any(|migrations| migrations
        == [
            ticketry_agent_execution::MERGE_MIGRATION_ID,
            ticketry_agent_execution::RECOVERY_MIGRATION_ID,
        ]));
    assert!(migrations.windows(2).any(|migrations| migrations
        == [
            ticketry_work_management::ATTACHMENT_DIGEST_MIGRATION_ID,
            ticketry_work_management::SPRINT_GOAL_ORDER_MIGRATION_ID,
        ]));
    for id in [
        ticketry_agent_execution::PIPELINE_MIGRATION_ID,
        ticketry_agent_execution::MERGE_MIGRATION_ID,
        ticketry_agent_execution::RECOVERY_MIGRATION_ID,
    ] {
        let rows = database
            .query_all_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT migration_id FROM ticketry_stage_pipeline_migrations WHERE migration_id=?",
                [id.into()],
            ))
            .await
            .unwrap();
        assert_eq!(
            rows.len(),
            1,
            "each pipeline ledger is installed exactly once"
        );
    }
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
        0 => {
            provider_catalog_migrations::install_provider_catalog_migration(
                database,
                support::catalog_step(44),
            )
            .await
        }
        1 => ticketry_work_management::install_project_onboarding_schema(database).await,
        2 => ticketry_work_management::install_launch_binding_entry_skill_schema(database).await,
        3 => ticketry_work_management::install_workflow_color_schema(database).await,
        4 => ticketry_work_management::install_workspace_tab_order_schema(database).await,
        5 => ticketry_work_management::install_module_presentation_schema(database).await,
        6 => {
            provider_catalog_migrations::install_provider_catalog_migration(
                database,
                support::catalog_step(51),
            )
            .await
        }
        _ => unreachable!(),
    };
    result.expect_err("the injected step fault must stop the migration")
}

async fn complete_before(database: &DatabaseConnection, stop: usize) {
    if stop > 0 {
        provider_catalog_migrations::install_provider_catalog_migration(
            database,
            support::catalog_step(44),
        )
        .await
        .unwrap();
    }
    if stop > 1 {
        ticketry_work_management::install_project_onboarding_schema(database)
            .await
            .unwrap();
    }
    if stop > 2 {
        ticketry_work_management::install_launch_binding_entry_skill_schema(database)
            .await
            .unwrap();
    }
    if stop > 3 {
        ticketry_work_management::install_workflow_color_schema(database)
            .await
            .unwrap();
    }
    if stop > 4 {
        ticketry_work_management::install_workspace_tab_order_schema(database)
            .await
            .unwrap();
    }
    if stop > 5 {
        ticketry_work_management::install_module_presentation_schema(database)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn every_step_rolls_back_an_injected_failure_and_then_resumes() {
    let faults = [
        (
            "CREATE TRIGGER fail_step BEFORE INSERT ON worktracker_agentmodel WHEN NEW.name LIKE 'gpt-5.6-%' BEGIN SELECT RAISE(ABORT,'0044'); END",
            "DROP TRIGGER fail_step",
            support::catalog_step(44).ledger_table(),
        ),
        (
            "CREATE TRIGGER fail_step BEFORE UPDATE ON worktracker_project BEGIN SELECT RAISE(ABORT,'0045'); END",
            "DROP TRIGGER fail_step",
            ticketry_work_management::PROJECT_ONBOARDING_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_launch_binding_entry_skill_migration AS SELECT 1",
            "DROP VIEW ticketry_launch_binding_entry_skill_migration",
            ticketry_work_management::LAUNCH_BINDING_ENTRY_SKILL_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_workflow_color_migration AS SELECT 1",
            "DROP VIEW ticketry_workflow_color_migration",
            ticketry_work_management::WORKFLOW_COLOR_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW ticketry_workspace_tab_order_migration AS SELECT 1",
            "DROP VIEW ticketry_workspace_tab_order_migration",
            ticketry_work_management::WORKSPACE_TAB_ORDER_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE VIEW worktracker_modulepresentation AS SELECT 1",
            "DROP VIEW worktracker_modulepresentation",
            ticketry_work_management::MODULE_PRESENTATION_MIGRATION_LEDGER_TABLE,
        ),
        (
            "CREATE TRIGGER fail_step BEFORE INSERT ON worktracker_agentmodel WHEN NEW.name='gpt-5.3-codex-spark' BEGIN SELECT RAISE(ABORT,'0051'); END",
            "DROP TRIGGER fail_step",
            support::catalog_step(51).ledger_table(),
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
            (id, project_id, name, status, created_at, updated_at)
            VALUES ('{id}', '{}', 'Sprint', '{status}', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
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
    database
        .execute_unprepared(
            "INSERT INTO worktracker_sprint_goal (id,sprint_id,position,text,created_at,updated_at)
        VALUES ('g2','s1',1,'Equal position',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
        )
        .await
        .expect("independently created Sprint Goals may share a position");
    let ordered_goals = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT id FROM worktracker_sprint_goal WHERE sprint_id='s1' ORDER BY position, id",
        ))
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get::<String>("", "id").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ordered_goals, ["g1", "g2"]);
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
