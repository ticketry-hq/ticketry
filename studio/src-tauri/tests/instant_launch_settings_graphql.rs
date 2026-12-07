use sea_orm::{ConnectionTrait, Database};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_graphql_schema::initialize_with_keybinding_settings_and_install;

fn request(query: &str, variables: serde_json::Value) -> String {
    serde_json::json!({ "query": query, "variables": variables }).to_string()
}

async fn fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let foundation_path = directory.path().join("rust-core.sqlite3");
    let settings_path = directory.path().join("state.db");
    let database = Database::connect(format!("sqlite:{}?mode=rwc", settings_path.display()))
        .await
        .unwrap();
    database
        .execute_unprepared(
            r#"CREATE TABLE app_settings (
                scope varchar NOT NULL, "key" varchar NOT NULL,
                value varchar NOT NULL, updated_at varchar NOT NULL,
                PRIMARY KEY (scope, "key")
            );"#,
        )
        .await
        .unwrap();
    database.close().await.unwrap();
    (directory, foundation_path, settings_path)
}

async fn execute(
    api: &TransportApiImpl,
    query: &str,
    variables: serde_json::Value,
) -> serde_json::Value {
    serde_json::from_str(&api.clone().graphql_execute(request(query, variables)).await).unwrap()
}

#[tokio::test]
async fn instant_settings_round_trip_through_one_fixed_identity_model_write() {
    let (_directory, foundation_path, settings_path) = fixture().await;
    let api = TransportApiImpl::new();
    initialize_with_keybinding_settings_and_install(&foundation_path, &settings_path, &api)
        .await
        .unwrap();

    let missing = execute(
        &api,
        "query InstantSetting { instant_launch_setting { value } }",
        serde_json::Value::Null,
    )
    .await;
    assert_eq!(
        missing["data"]["instant_launch_setting"],
        serde_json::Value::Null
    );

    let updated = execute(
        &api,
        "mutation Save($prompt: String!, $close: Boolean!) { update_instant_launch_setting(initial_prompt: $prompt, auto_close: $close) { scope key value updated_at } }",
        serde_json::json!({
            "prompt": "Keep generated contracts generated.",
            "close": true
        }),
    )
    .await;
    let setting = &updated["data"]["update_instant_launch_setting"];
    assert_eq!(setting["scope"], "host");
    assert_eq!(setting["key"], "instant_launch");
    assert_eq!(
        setting["value"],
        serde_json::json!({
            "initial_prompt": "Keep generated contracts generated.",
            "auto_close": true,
            "default_host": "terminal"
        })
    );
    assert!(setting["updated_at"]
        .as_str()
        .is_some_and(|value| !value.is_empty()));

    let loaded = execute(
        &api,
        "query InstantSetting { instant_launch_setting { scope key value updated_at } }",
        serde_json::Value::Null,
    )
    .await;
    assert_eq!(loaded["data"]["instant_launch_setting"], *setting);
}

#[tokio::test]
async fn instant_setting_contract_allowlists_only_prompt_auto_close_and_default_host() {
    let sdl = ticketry_graphql_schema::generated_schema_sdl()
        .await
        .unwrap();

    assert!(sdl.contains("instant_launch_setting: KeybindingSetting"));
    assert!(sdl.contains(
        "update_instant_launch_setting(initial_prompt: String!, auto_close: Boolean!, default_host: String): KeybindingSetting!"
    ));
    assert!(!sdl.contains("keybindingSettingCreateOne"));
    assert!(!sdl.contains("keybindingSettingCreateBatch"));
    assert!(!sdl.contains("keybindingSettingUpdate"));
    assert!(!sdl.contains("keybindingSettingDelete"));
}

#[tokio::test]
async fn oversized_initial_prompt_is_rejected_before_the_model_write() {
    let (_directory, foundation_path, settings_path) = fixture().await;
    let api = TransportApiImpl::new();
    initialize_with_keybinding_settings_and_install(&foundation_path, &settings_path, &api)
        .await
        .unwrap();
    let oversized = "x".repeat(ticketry_settings::MAX_INITIAL_PROMPT_CHARACTERS + 1);

    let response = execute(
        &api,
        "mutation Save($prompt: String!, $close: Boolean!) { update_instant_launch_setting(initial_prompt: $prompt, auto_close: $close) { value } }",
        serde_json::json!({ "prompt": oversized, "close": false }),
    )
    .await;

    assert_eq!(
        response["errors"][0]["extensions"]["code"],
        "instant_launch_setting_invalid"
    );
    let database = Database::connect(format!("sqlite:{}?mode=rw", settings_path.display()))
        .await
        .unwrap();
    let count = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM app_settings".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(count, 0);
}

const SAVE_WITH_HOST: &str = "mutation Save($prompt: String!, $close: Boolean!, $host: String) { update_instant_launch_setting(initial_prompt: $prompt, auto_close: $close, default_host: $host) { value } }";
const SAVE_WITHOUT_HOST: &str = "mutation Save($prompt: String!, $close: Boolean!) { update_instant_launch_setting(initial_prompt: $prompt, auto_close: $close) { value } }";

async fn stored_rows(settings_path: &std::path::Path) -> i64 {
    let database = Database::connect(format!("sqlite:{}?mode=rw", settings_path.display()))
        .await
        .unwrap();
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM app_settings".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap()
}

#[tokio::test]
async fn default_host_is_saved_and_an_omitted_host_keeps_it() {
    let (_directory, foundation_path, settings_path) = fixture().await;
    let api = TransportApiImpl::new();
    initialize_with_keybinding_settings_and_install(&foundation_path, &settings_path, &api)
        .await
        .unwrap();

    let chat = execute(
        &api,
        SAVE_WITH_HOST,
        serde_json::json!({ "prompt": "", "close": false, "host": "t3_thread" }),
    )
    .await;
    assert_eq!(
        chat["data"]["update_instant_launch_setting"]["value"]["default_host"],
        "t3_thread"
    );

    let prompt_only = execute(
        &api,
        SAVE_WITHOUT_HOST,
        serde_json::json!({ "prompt": "A new starter prompt.", "close": false }),
    )
    .await;
    assert_eq!(
        prompt_only["data"]["update_instant_launch_setting"]["value"],
        serde_json::json!({
            "initial_prompt": "A new starter prompt.",
            "auto_close": false,
            "default_host": "t3_thread"
        })
    );
}

#[tokio::test]
async fn an_unknown_or_null_default_host_is_refused_before_the_model_write() {
    let (_directory, foundation_path, settings_path) = fixture().await;
    let api = TransportApiImpl::new();
    initialize_with_keybinding_settings_and_install(&foundation_path, &settings_path, &api)
        .await
        .unwrap();

    for host in [serde_json::json!("chat"), serde_json::Value::Null] {
        let response = execute(
            &api,
            SAVE_WITH_HOST,
            serde_json::json!({ "prompt": "", "close": false, "host": host }),
        )
        .await;
        assert_eq!(
            response["errors"][0]["extensions"]["code"], "instant_launch_setting_invalid",
            "{host}"
        );
        assert_eq!(
            response["errors"][0]["extensions"]["field"], "default_host",
            "{host}"
        );
    }
    assert_eq!(stored_rows(&settings_path).await, 0);
}

#[tokio::test]
async fn a_row_saved_before_default_host_existed_keeps_terminal() {
    let (_directory, foundation_path, settings_path) = fixture().await;
    let database = Database::connect(format!("sqlite:{}?mode=rw", settings_path.display()))
        .await
        .unwrap();
    database
        .execute_unprepared(
            r#"INSERT INTO app_settings (scope, "key", value, updated_at)
               VALUES ('host', 'instant_launch',
                       '{"initial_prompt":"Old prompt.","auto_close":true}',
                       '2026-01-01T00:00:00Z');"#,
        )
        .await
        .unwrap();
    database.close().await.unwrap();
    let api = TransportApiImpl::new();
    initialize_with_keybinding_settings_and_install(&foundation_path, &settings_path, &api)
        .await
        .unwrap();

    let loaded = execute(
        &api,
        "query InstantSetting { instant_launch_setting { value } }",
        serde_json::Value::Null,
    )
    .await;
    assert_eq!(
        loaded["data"]["instant_launch_setting"]["value"]["initial_prompt"],
        "Old prompt."
    );

    let saved = execute(
        &api,
        SAVE_WITHOUT_HOST,
        serde_json::json!({ "prompt": "Old prompt.", "close": true }),
    )
    .await;
    assert_eq!(
        saved["data"]["update_instant_launch_setting"]["value"]["default_host"],
        "terminal"
    );
}
