//! Refreshing saved models from a provider, one provider at a time.
#[allow(dead_code)]
mod support;

use std::sync::Mutex;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use support::{catalog_contents, catalog_snapshot};
use ticketry_provider::{CatalogCommand, Provider};
use ticketry_settings::{
    ProviderCatalogService, ProviderModelRefresh, ProviderModelSource, ProviderModelsRefresh,
};

/// Answers each read with the next scripted result and records who was asked.
struct ScriptedSource {
    answers: Mutex<Vec<Result<Vec<u8>, String>>>,
    asked: Mutex<Vec<(Provider, CatalogCommand)>>,
}

impl ScriptedSource {
    fn new(answers: Vec<Result<Vec<u8>, String>>) -> Self {
        Self {
            answers: Mutex::new(answers),
            asked: Mutex::default(),
        }
    }
}

#[async_trait::async_trait]
impl ProviderModelSource for ScriptedSource {
    async fn read(&self, provider: Provider, command: CatalogCommand) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push((provider, command));
        self.answers.lock().unwrap().remove(0)
    }
}

fn codex_models(models: &[(&str, &[&str])]) -> Result<Vec<u8>, String> {
    let models = models
        .iter()
        .map(|(slug, efforts)| {
            serde_json::json!({
                "slug": slug,
                "visibility": "list",
                "supported_reasoning_levels": efforts
                    .iter()
                    .map(|effort| serde_json::json!({"effort": effort}))
                    .collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    Ok(serde_json::json!({"models": models})
        .to_string()
        .into_bytes())
}

const SAVED_SETTING: &str = r#"{"codex_profiles":["work"],"global_default":{"provider":"codex","profile":null,"model":"gpt-old","reasoning":"high"}}"#;

/// Codex, Claude and Gemini with one saved model each, plus the shipped GLM row.
async fn fixture() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = support::open(0).await;
    database
        .execute_unprepared(&format!(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE app_settings (scope TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated_at TEXT NOT NULL, PRIMARY KEY (scope, key));
             CREATE TABLE worktracker_launchbinding (id INTEGER PRIMARY KEY, model_id TEXT REFERENCES worktracker_agentmodel(id));
             INSERT INTO app_settings VALUES ('host', 'provider_catalog', '{SAVED_SETTING}', '2026-01-01');
             INSERT INTO worktracker_provider VALUES ('claude-id', 'claude', 1, 1), ('gemini-id', 'gemini', 0, 1), ('agy-id', 'agy', 1, 1);
             INSERT INTO worktracker_reasoninglevel VALUES ('high-id', 'high');
             INSERT INTO worktracker_agentmodel VALUES
                ('opus-id', 'claude-id', 'opus'), ('gemini-pro-id', 'gemini-id', 'gemini-pro'),
                ('old-id', 'codex-id', 'gpt-old'), ('stays-id', 'codex-id', 'gpt-stays'),
                ('glm-id', 'codex-id', 'glm-5.3-flash');
             INSERT INTO worktracker_agentmodelreasoninglevel (agent_model_id, reasoning_level_id) VALUES
                ('old-id', 'high-id'), ('stays-id', 'high-id'), ('opus-id', 'high-id');"
        ))
        .await
        .unwrap();
    (directory, database)
}

async fn refresh(
    database: &DatabaseConnection,
    answers: Vec<Result<Vec<u8>, String>>,
) -> ProviderModelsRefresh {
    ProviderCatalogService::new(database.clone())
        .refresh_models(&ScriptedSource::new(answers))
        .await
        .unwrap()
}

fn outcome(result: &ProviderModelsRefresh, provider: &str) -> ProviderModelRefresh {
    result
        .outcomes
        .iter()
        .find(|outcome| outcome.provider == provider)
        .unwrap()
        .clone()
}

async fn text(database: &DatabaseConnection, sql: &str) -> String {
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            sql,
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "value")
        .unwrap()
}

#[tokio::test]
async fn a_refresh_replaces_only_the_models_the_provider_lists() {
    let (_directory, database) = fixture().await;
    let source = ScriptedSource::new(vec![codex_models(&[
        ("gpt-stays", &["low", "high", "persistent"]),
        ("gpt-new", &["low"]),
    ])]);

    let result = ProviderCatalogService::new(database.clone())
        .refresh_models(&source)
        .await
        .unwrap();

    // Only an activated provider with a live list is asked.
    let asked = source.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Provider::Codex);
    assert_eq!(asked[0].1.args, ["debug", "models"]);
    assert_eq!(
        catalog_contents(&database).await,
        [
            ("gemini-pro", &[][..]),
            ("glm-5.3-flash", &[]),
            ("gpt-new", &["low"]),
            ("gpt-stays", &["high", "low", "persistent"]),
            ("opus", &["high"]),
        ]
        .map(|(name, efforts)| (
            name.to_owned(),
            efforts.iter().map(|effort| (*effort).to_owned()).collect()
        ))
    );
    assert_eq!(
        text(
            &database,
            "SELECT id AS value FROM worktracker_agentmodel WHERE name = 'gpt-stays'"
        )
        .await,
        "stays-id"
    );
    assert_eq!(
        result.catalog,
        ProviderCatalogService::new(database).load().await.unwrap()
    );
}

#[tokio::test]
async fn every_activated_provider_reports_its_own_outcome() {
    let (_directory, database) = fixture().await;
    let result = refresh(&database, vec![codex_models(&[("gpt-new", &[])])]).await;

    assert_eq!(
        result
            .outcomes
            .iter()
            .map(|outcome| (outcome.provider.as_str(), outcome.status.as_str()))
            .collect::<Vec<_>>(),
        [("claude", "unavailable"), ("codex", "refreshed")]
    );
    assert!(result
        .outcomes
        .iter()
        .all(|outcome| outcome.detail.is_none()));
}

#[tokio::test]
async fn activation_profiles_and_a_default_whose_model_vanished_are_untouched() {
    let (_directory, database) = fixture().await;
    let before = ProviderCatalogService::new(database.clone())
        .load()
        .await
        .unwrap();
    let result = refresh(&database, vec![codex_models(&[("gpt-new", &["low"])])]).await;

    assert!(!result
        .catalog
        .agent_models
        .iter()
        .any(|model| model.name == "gpt-old"));
    assert_eq!(result.catalog.global_default, before.global_default);
    assert_eq!(result.catalog.codex_profiles, before.codex_profiles);
    assert_eq!(result.catalog.providers, before.providers);
    assert_eq!(
        text(&database, "SELECT value FROM app_settings").await,
        SAVED_SETTING
    );
}

#[tokio::test]
async fn a_failed_provider_keeps_every_row_and_can_be_retried() {
    let (_directory, database) = fixture().await;
    let before = catalog_snapshot(&database).await;
    for (answer, detail) in [
        (
            Err("The codex command took too long to answer.".to_owned()),
            "The codex command took too long to answer.",
        ),
        (
            Ok(b"not json".to_vec()),
            "Codex returned a model list Ticketry could not read.",
        ),
        (codex_models(&[]), "Codex returned no models."),
    ] {
        let result = refresh(&database, vec![answer]).await;
        let codex = outcome(&result, "codex");
        assert_eq!(codex.status, "failed");
        assert_eq!(codex.detail.as_deref(), Some(detail));
        assert_eq!(outcome(&result, "claude").status, "unavailable");
        assert_eq!(catalog_snapshot(&database).await, before);
    }

    let retried = refresh(&database, vec![codex_models(&[("gpt-new", &[])])]).await;
    assert_eq!(outcome(&retried, "codex").status, "refreshed");
}

#[tokio::test]
async fn a_failed_save_rolls_back_the_whole_provider() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared(
            "CREATE TRIGGER refuse_delete BEFORE DELETE ON worktracker_agentmodel
             BEGIN SELECT RAISE(ABORT, 'refused'); END",
        )
        .await
        .unwrap();
    let before = catalog_snapshot(&database).await;

    let result = refresh(&database, vec![codex_models(&[("gpt-new", &["low"])])]).await;

    let codex = outcome(&result, "codex");
    assert_eq!(codex.status, "failed");
    assert!(codex
        .detail
        .unwrap()
        .starts_with("The new models could not be saved: "));
    assert_eq!(catalog_snapshot(&database).await, before);
}

#[tokio::test]
async fn repeating_a_refresh_changes_no_row() {
    let (_directory, database) = fixture().await;
    let models: &[(&str, &[&str])] = &[("gpt-new", &["low", "high"]), ("gpt-plain", &[])];
    refresh(&database, vec![codex_models(models)]).await;
    let first = catalog_snapshot(&database).await;
    refresh(&database, vec![codex_models(models)]).await;
    assert_eq!(catalog_snapshot(&database).await, first);
}

#[tokio::test]
async fn a_withdrawn_model_a_workflow_names_is_kept_and_reported() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared("INSERT INTO worktracker_launchbinding VALUES (1, 'old-id')")
        .await
        .unwrap();

    let result = refresh(&database, vec![codex_models(&[("gpt-new", &[])])]).await;

    let codex = outcome(&result, "codex");
    assert_eq!(codex.status, "refreshed");
    assert_eq!(codex.retained_models.0, ["gpt-old"]);
    let names = catalog_contents(&database)
        .await
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    assert!(names.contains(&"gpt-old".to_owned()));
    assert!(!names.contains(&"gpt-stays".to_owned()));
}

#[tokio::test]
async fn nothing_is_asked_when_no_provider_is_activated() {
    let (_directory, database) = fixture().await;
    database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 0")
        .await
        .unwrap();
    assert!(refresh(&database, vec![]).await.outcomes.is_empty());
}
