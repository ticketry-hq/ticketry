use super::{baseline, sync, BoardBackend, BoardLink, Value};
use serde_json::json;
use ticketry_settings::{assign_board_person, BoardPersonChoice};

async fn read(board: &BoardBackend) -> Value {
    let result = board
        .graphql("{resume_point_setting{scope value}}", json!({}))
        .await;
    assert!(result["errors"].is_null(), "{result}");
    result["data"]["resume_point_setting"]["value"].clone()
}

async fn write(board: &BoardBackend, value: &Value) {
    let result = board
        .graphql(
            "mutation($value:Json!){update_resume_point_setting(value:$value){value}}",
            json!({"value":value}),
        )
        .await;
    assert!(result["errors"].is_null(), "{result}");
}

#[tokio::test]
async fn the_resume_point_follows_one_person_and_the_later_mac_wins() {
    let (desk, module, project) = baseline().await;
    let travel = BoardBackend::joined_from(&desk, 1_000).await;
    let workshop = BoardBackend::joined_from(&desk, 1_500).await;
    desk.install_sync(&[&travel, &workshop]).await;
    let alice = assign_board_person(
        desk.database(),
        "Desk Mac",
        BoardPersonChoice::new_person("Alice"),
    )
    .await
    .unwrap();
    let mut travel_link = BoardLink::new();
    sync(&desk, &travel, &mut travel_link).await;
    assign_board_person(
        travel.database(),
        "Travel Mac",
        BoardPersonChoice::Existing(alice.person_id),
    )
    .await
    .unwrap();
    assign_board_person(
        workshop.database(),
        "Workshop Mac",
        BoardPersonChoice::new_person("Bob"),
    )
    .await
    .unwrap();
    let desktop_point = json!({
        "projectId": project, "moduleId": module,
        "selectedTicketByModule": { (&module): "desk-ticket" },
        "activeTabByTicket": {"desk-ticket":{"kind":"doc","relPath":"SPEC.md"}},
    });
    let personal_point = json!({
        "projectId": project, "moduleId": module,
        "selectedTicketByModule": { (&module): "workshop-ticket" },
        "activeTabByTicket": {"workshop-ticket":{"kind":"details"}},
    });
    write(&desk, &desktop_point).await;
    write(&workshop, &personal_point).await;
    let mut invalid = desktop_point.clone();
    invalid["panelLayout"] = json!([25, 75]);
    let rejected = desk
        .graphql(
            "mutation($value:Json!){update_resume_point_setting(value:$value){value}}",
            json!({"value":invalid}),
        )
        .await;
    assert!(rejected["errors"].is_array(), "{rejected}");
    sync(&desk, &travel, &mut travel_link).await;
    assert_eq!(read(&travel).await, desktop_point);

    let mut travel_point = desktop_point.clone();
    travel_point["activeTabByTicket"]["desk-ticket"] =
        json!({"kind":"chat","agentRunId":"chat-run"});
    // An observed edit is later even though the local wall clock is slower.
    write(&travel, &travel_point).await;
    sync(&desk, &travel, &mut travel_link).await;
    assert_eq!(read(&desk).await, travel_point);

    let mut workshop_link = BoardLink::new();
    sync(&desk, &workshop, &mut workshop_link).await;
    assert_eq!(read(&desk).await, travel_point);
    assert_eq!(read(&workshop).await, personal_point);
}
