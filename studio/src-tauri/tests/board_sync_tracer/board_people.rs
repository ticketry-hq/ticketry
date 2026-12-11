use super::{baseline, edit, sync, BoardBackend, BoardLink, Value};
use serde_json::json;
use ticketry_settings::{assign_board_person, BoardPersonChoice};

async fn graphql(board: &BoardBackend, document: &str, variables: Value) -> Value {
    let response = board.graphql(document, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"].clone()
}

pub(super) async fn set_prompt(board: &BoardBackend, prompt: &str) {
    graphql(
        board,
        "mutation($prompt:String!){update_instant_launch_setting(initial_prompt:$prompt,auto_close:false){scope}}",
        json!({"prompt": prompt}),
    )
    .await;
}

pub(super) async fn prompt(board: &BoardBackend) -> Value {
    graphql(board, "{instant_launch_setting{value}}", json!({})).await["instant_launch_setting"]
        ["value"]
        .clone()
}

#[tokio::test]
async fn one_person_shares_preferences_across_macs_without_affecting_another_person() {
    let (studio, _, project) = baseline().await;
    let travel = BoardBackend::joined_from(&studio, 1_500).await;
    let workshop = BoardBackend::joined_from(&studio, 1_000).await;
    studio.install_sync(&[&travel, &workshop]).await;
    let alice_choice = BoardPersonChoice::new_person("Alice");
    let alice = assign_board_person(studio.database(), "Studio Mac", alice_choice.clone())
        .await
        .unwrap();
    assert_eq!(
        assign_board_person(studio.database(), "Studio Mac", alice_choice)
            .await
            .unwrap(),
        alice,
    );
    let mut travel_link = BoardLink::new();
    sync(&studio, &travel, &mut travel_link).await;
    let travel_actor = assign_board_person(
        travel.database(),
        "Travel Mac",
        BoardPersonChoice::Existing(alice.person_id.clone()),
    )
    .await
    .unwrap();
    assert_eq!(travel_actor.person_id, alice.person_id);
    let bob = assign_board_person(
        workshop.database(),
        "Workshop Mac",
        BoardPersonChoice::new_person("Bob"),
    )
    .await
    .unwrap();
    assert_ne!(bob.person_id, alice.person_id);

    set_prompt(&studio, "Alice starts here").await;
    set_prompt(&workshop, "Bob starts elsewhere").await;
    graphql(
        &studio,
        "mutation { update_instant_launch_setting(initial_prompt:\"Alice starts here\",auto_close:false,default_host:\"t3_thread\"){value} }",
        json!({}),
    ).await;
    let bindings = json!([{
        "context":"global", "actionId":"settings",
        "chord":{"key":",","alt":false,"control":false,"meta":true,"shift":false}
    }]);
    graphql(
        &studio,
        "mutation($bindings:Json!){update_keybinding_setting(value:$bindings){value}}",
        json!({"bindings":bindings}),
    )
    .await;
    graphql(
        &studio,
        "mutation { update_global_mcp_setup_setting(decision:\"accepted\"){value} }",
        json!({}),
    )
    .await;
    graphql(
        &travel,
        "mutation { update_global_mcp_setup_setting(decision:\"skipped\"){value} }",
        json!({}),
    )
    .await;
    graphql(
        &studio,
        r#"mutation {
            update_provider_catalog(
                activated_providers: ["codex"], codex_profiles: ["studio-profile"],
                default_provider: "codex"
            ) { providers { slug } }
        }"#,
        json!({}),
    )
    .await;
    graphql(
        &workshop,
        "mutation { update_provider_catalog(activated_providers: [], codex_profiles: []) { providers { slug } } }",
        json!({}),
    )
    .await;
    let studio_preference = prompt(&studio).await;
    let workshop_preference = prompt(&workshop).await;
    assert_ne!(studio_preference, workshop_preference);

    let mut travel_status = travel.status(&project, None);
    assert_eq!(
        travel_status.next().await["__typename"],
        "RunStatusSnapshot"
    );
    assert_eq!(
        travel_status.next().await["__typename"],
        "RunStatusCaughtUp"
    );

    let mut workshop_link = BoardLink::new();
    sync(&studio, &workshop, &mut workshop_link).await;
    sync(&studio, &travel, &mut travel_link).await;
    let preferences = travel_status.next().await;
    assert_eq!(preferences["event_kind"], "board_preferences.changed");
    assert_eq!(
        preferences["payload"],
        json!({"keys":["instant_launch", "keybindings", "provider_catalog"]})
    );
    assert_eq!(prompt(&travel).await, studio_preference);
    assert_eq!(prompt(&workshop).await, workshop_preference);
    assert_eq!(studio_preference["default_host"], "t3_thread");
    let query = "{keybinding_setting{value} global_mcp_setup_setting{value}}";
    let travel_settings = graphql(&travel, query, json!({})).await;
    assert_eq!(travel_settings["keybinding_setting"]["value"], bindings);
    assert_eq!(
        travel_settings["global_mcp_setup_setting"]["value"]["decision"],
        "skipped"
    );
    let workshop_settings = graphql(&workshop, query, json!({})).await;
    assert_ne!(workshop_settings["keybinding_setting"]["value"], bindings);
    let catalog_query =
        "{provider_catalog{providers{slug} codex_profiles global_default{provider}}}";
    let travel_catalog = graphql(&travel, catalog_query, json!({})).await;
    assert_eq!(
        travel_catalog["provider_catalog"]["providers"],
        json!([{"slug":"codex"}])
    );
    assert_eq!(
        travel_catalog["provider_catalog"]["global_default"]["provider"],
        "codex"
    );
    assert_eq!(
        travel_catalog["provider_catalog"]["codex_profiles"],
        json!([])
    );
    let workshop_catalog = graphql(&workshop, catalog_query, json!({})).await;
    assert_eq!(workshop_catalog["provider_catalog"]["providers"], json!([]));
    assert!(workshop_catalog["provider_catalog"]["global_default"].is_null());

    set_prompt(&travel, "Alice continues on the road").await;
    let travel_preference = prompt(&travel).await;
    assert_ne!(studio_preference, travel_preference);
    sync(&studio, &travel, &mut travel_link).await;
    sync(&studio, &workshop, &mut workshop_link).await;
    assert_eq!(prompt(&studio).await, travel_preference);
    assert_eq!(prompt(&workshop).await, workshop_preference);

    graphql(
        &studio,
        "mutation($id:String!){update_person(id:$id,name:\"Robert\"){id name}}",
        json!({"id": bob.person_id}),
    )
    .await;
    sync(&studio, &workshop, &mut workshop_link).await;
    let people = graphql(
        &workshop,
        "{ boardPeople { nodes { id name } } }",
        json!({}),
    )
    .await;
    assert!(people["boardPeople"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|person| { person["id"] == bob.person_id && person["name"] == "Robert" }));
}

#[tokio::test]
async fn settlement_keeps_both_authors_after_their_mac_is_removed() {
    use sea_orm::EntityTrait;
    use ticketry_entities::BoardMacEntity;
    let (studio, id, _) = baseline().await;
    let workshop = BoardBackend::joined_from(&studio, 1_000).await;
    studio.install_sync(&[&workshop]).await;
    for (board, mac, person) in [
        (&studio, "Studio Mac", "Alice"),
        (&workshop, "Workshop Mac", "Bob"),
    ] {
        assign_board_person(board.database(), mac, BoardPersonChoice::new_person(person))
            .await
            .unwrap();
    }
    edit(&studio, &id, Some("Winner"), None).await;
    edit(&workshop, &id, Some("Replaced"), None).await;
    let mut link = BoardLink::new();
    sync(&studio, &workshop, &mut link).await;
    BoardMacEntity::delete_by_id(workshop.mac_id().to_string())
        .exec(studio.database())
        .await
        .unwrap();
    let result = graphql(
        &studio,
        "{worktrackerTicketHistory{nodes{winningMacName replacedMacName winningPersonLabel replacedPersonLabel}}}",
        json!({}),
    )
    .await;
    let line = &result["worktrackerTicketHistory"]["nodes"][0];
    assert_eq!(line["winningMacName"], "Studio Mac");
    assert_eq!(line["winningPersonLabel"], "Alice");
    assert_eq!(line["replacedMacName"], "Workshop Mac");
    assert_eq!(line["replacedPersonLabel"], "Bob");
}
