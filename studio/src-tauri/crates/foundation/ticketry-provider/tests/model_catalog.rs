use ticketry_provider::{
    provider_contract, CatalogRefreshPolicy, DiscoveredModel, Provider, ProviderErrorCode,
};

fn model(slug: &str, visibility: &str, efforts: &[&str]) -> serde_json::Value {
    serde_json::json!({
        "slug": slug,
        "display_name": slug,
        "visibility": visibility,
        "supported_reasoning_levels": efforts
            .iter()
            .map(|effort| serde_json::json!({"effort": effort, "description": ""}))
            .collect::<Vec<_>>(),
    })
}

fn parse(value: serde_json::Value) -> Result<Vec<DiscoveredModel>, ProviderErrorCode> {
    provider_contract(Provider::Codex)
        .parse_model_catalog(value.to_string().as_bytes())
        .map_err(|error| error.code)
}

#[test]
fn codex_offers_its_listed_models_with_reasoning_in_provider_order() {
    assert_eq!(
        parse(serde_json::json!({"models": [
            model("gpt-6.3-astra", "list", &["low", "high", "persistent"]),
            model("codex-auto-review", "hide", &["low"]),
            model("gpt-plain", "list", &[]),
        ]})),
        Ok(vec![
            DiscoveredModel {
                name: "gpt-6.3-astra".into(),
                efforts: vec!["low".into(), "high".into(), "persistent".into()],
            },
            DiscoveredModel {
                name: "gpt-plain".into(),
                efforts: vec![],
            },
        ])
    );
}

#[test]
fn an_unreadable_or_empty_codex_catalog_is_refused_whole() {
    for value in [
        serde_json::json!([]),
        serde_json::json!({"models": []}),
        serde_json::json!({"models": [model("hidden", "hide", &[])]}),
        serde_json::json!({"models": [model("ok", "list", &[]), {"slug": "no-shape"}]}),
        serde_json::json!({"models": [model("ok", "list", &[]), model(" padded", "list", &[])]}),
        serde_json::json!({"models": [model("twice", "list", &[]), model("twice", "list", &[])]}),
        serde_json::json!({"models": [model("ok", "list", &["low", "low"])]}),
        serde_json::json!({"models": [model("ok", "list", &["line\nbreak"])]}),
    ] {
        assert_eq!(
            parse(value.clone()),
            Err(ProviderErrorCode::InvalidModelCatalog),
            "{value}"
        );
    }
    assert!(provider_contract(Provider::Codex)
        .parse_model_catalog(b"{\"models\": [")
        .is_err());
}

#[test]
fn providers_without_a_catalog_command_never_claim_a_live_list() {
    for provider in [Provider::Claude, Provider::Gemini, Provider::Agy] {
        let contract = provider_contract(provider);
        assert_eq!(
            contract.refresh_policy(),
            CatalogRefreshPolicy::PersistedDatabase
        );
        assert_eq!(
            contract
                .parse_model_catalog(br#"{"models": []}"#)
                .unwrap_err()
                .code,
            ProviderErrorCode::InvalidModelCatalog
        );
    }
}
