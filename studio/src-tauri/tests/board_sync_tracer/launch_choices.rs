use super::{baseline, sync, BoardBackend, BoardLink, Value};
use serde_json::json;
use ticketry_settings::{assign_board_person, BoardPersonChoice};

const STORY_TYPE: &str = "018f0000-0000-7000-8000-00000000a001";
const IMPLEMENT: &str = "018f0000-0000-7000-8000-00000000a002";

async fn read(board: &BoardBackend) -> Value {
    let result = board
        .graphql("{launch_choice_setting{scope value}}", json!({}))
        .await;
    assert!(result["errors"].is_null(), "{result}");
    result["data"]["launch_choice_setting"]["value"].clone()
}

async fn write(board: &BoardBackend, target: &str, value: &Value) -> Value {
    board
        .graphql(
            "mutation($target:String!,$value:Json!){update_launch_choice_setting(target:$target,value:$value){value}}",
            json!({"target":target,"value":value}),
        )
        .await
}

#[tokio::test]
async fn a_persons_launch_choices_follow_them_to_their_other_macs_only() {
    let (desk, _, _) = baseline().await;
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

    let stage = format!("stage:{STORY_TYPE}:{IMPLEMENT}");
    let choice = json!({
        "choice": {"provider":"claude","account":{"id":"claude_2","name":"Team"},"model":"claude-opus-5-5","reasoning":"high"},
        "macId": "travel-mac",
    });
    let saved = write(&desk, &stage, &choice).await;
    assert!(saved["errors"].is_null(), "{saved}");
    let refused = write(&desk, &stage, &json!({"macId":"travel-mac","window":3})).await;
    assert!(refused["errors"].is_array(), "{refused}");

    sync(&desk, &travel, &mut travel_link).await;
    let on_travel = read(&travel).await;
    assert_eq!(on_travel, read(&desk).await);
    let key = format!(
        "{}:{}",
        STORY_TYPE.replace('-', ""),
        IMPLEMENT.replace('-', "")
    );
    assert_eq!(on_travel["stages"][key], choice);

    let mut workshop_link = BoardLink::new();
    sync(&desk, &workshop, &mut workshop_link).await;
    assert!(read(&workshop).await["stages"]
        .as_object()
        .is_none_or(|stages| stages.is_empty()));
}
