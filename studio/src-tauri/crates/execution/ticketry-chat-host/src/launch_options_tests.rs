use serde_json::json;

use super::*;

fn settings() -> Value {
    json!({
        "providerInstances": {
            "claudeAgent": {"driver": "claudeAgent", "enabled": false},
            "claudeAgent_2": {"driver": "claudeAgent", "displayName": "Team"},
            "codex": {"driver": "codex"},
            "cursor": {"driver": "cursor"},
        },
        "favorites": [
            {"provider": "claudeAgent_2", "model": "claude-opus-5-5"},
            {"provider": "cursor", "model": "auto"},
        ],
        "providerModelPreferences": {
            "claudeAgent": {
                "hiddenModels": ["claude-haiku-5-5"],
                "modelOrder": ["claude-sonnet-5-6"],
            },
        },
    })
}

fn config() -> Value {
    let claude = json!([
        {"slug": "claude-opus-5-6", "name": "Opus 5.6", "isDefault": true, "aliases": ["opus"],
         "capabilities": {"optionDescriptors": [
            {"id": "fastMode", "type": "boolean"},
            {"id": "effort", "type": "select", "options": [
                {"id": "medium", "label": "Medium", "isDefault": true},
                {"id": "xhigh", "label": "Extra High"},
            ]},
         ]}},
        {"slug": "claude-haiku-5-5", "name": "Haiku 5.5"},
        {"slug": "claude-opus-4", "name": "Opus 4", "isLegacy": true},
        {"slug": "claude-sonnet-5-6", "name": "Sonnet 5.6"},
    ]);
    let ready = |id: &str, models: &Value| {
        json!({"instanceId": id, "installed": true, "enabled": true, "status": "ready",
               "auth": {"status": "authenticated", "email": "person@example.com"},
               "models": models})
    };
    json!({"providers": [
        {"instanceId": "claudeAgent", "installed": true, "enabled": false, "status": "disabled",
         "auth": {"status": "authenticated"}, "models": []},
        ready("claudeAgent_2", &claude),
        {"instanceId": "codex", "installed": true, "enabled": true, "status": "error",
         "auth": {"status": "unauthenticated"}, "models": []},
        ready("cursor", &json!([])),
    ]})
}

#[test]
fn accounts_carry_their_names_standing_and_nothing_private() {
    let listed = listing(&settings(), &config());
    let standing: Vec<_> = listed
        .accounts
        .iter()
        .map(|account| {
            (
                account.name.as_str(),
                account.provider.as_str(),
                account.usable(),
            )
        })
        .collect();
    assert_eq!(
        standing,
        [
            ("Claude", "claude", false),
            ("Team", "claude", true),
            ("Codex", "codex", false)
        ]
    );
    assert!(!serde_json::to_string(&listed.accounts)
        .unwrap()
        .contains("example.com"));
    assert_eq!(
        listed.favorites,
        [("claude".to_owned(), "claude-opus-5-5".to_owned())]
    );
}

#[test]
fn models_follow_the_persons_order_and_keep_hidden_ones_marked() {
    let listed = listing(&settings(), &config());
    let team = &listed.accounts[1];
    let models: Vec<_> = team
        .models
        .iter()
        .map(|model| (model.slug.as_str(), model.is_hidden))
        .collect();
    assert_eq!(
        models,
        [
            ("claude-sonnet-5-6", false),
            ("claude-opus-5-6", false),
            ("claude-haiku-5-5", true),
            ("claude-opus-4", true),
        ]
    );
    let opus = &team.models[1];
    assert_eq!(opus.default_effort.as_deref(), Some("medium"));
    assert_eq!(opus.efforts[1].label, "Extra High");
    assert!(team.has_model("opus") && !team.has_model("gpt-6"));
}

#[test]
fn a_chosen_account_is_known_by_id_or_by_name_on_another_mac() {
    let accounts = listing(&settings(), &config()).accounts;
    let find = |provider: &str, id: Option<&str>, name: &str| {
        let chosen = LaunchAccount {
            id: id.map(str::to_owned),
            name: name.to_owned(),
        };
        LaunchAccountOptions::find(&accounts, provider, &chosen).map(|found| found.id.clone())
    };
    let team = Some("claudeAgent_2".to_owned());
    assert_eq!(find("claude", Some("claudeAgent_2"), "Renamed"), team);
    assert_eq!(find("claude", Some("claudeAgent_team"), "team"), team);
    assert_eq!(find("claude", None, "EDS"), None);
    assert_eq!(find("codex", None, "Team"), None);
}
