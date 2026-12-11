use serde_json::json;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{accept_number_grant, activate_board_sharing, grant_join_numbers};

use super::{baseline, edit, read, sync, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn first_activation_claims_the_mac_person_and_number_authority_together() {
    let (left, ticket, _) = baseline().await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    let invalid = BoardPersonChoice::new_person("   ");
    assert!(activate_board_sharing(left.database(), "Office", invalid)
        .await
        .is_err());
    let background = field(
        &left,
        "{background_setting{value}}",
        json!({}),
        "background_setting",
    )
    .await;
    assert!(background.is_null());
    assert!(
        grant_join_numbers(left.database(), right.mac_id(), right.mac_id())
            .await
            .is_err()
    );
    let people = field(&left, "{boardPeople{nodes{id}}}", json!({}), "boardPeople").await;
    assert_eq!(people["nodes"], json!([]));

    let choice = BoardPersonChoice::new_person("Alex");
    let actor = activate_board_sharing(left.database(), "Office", choice.clone())
        .await
        .unwrap();
    let retry = activate_board_sharing(left.database(), "Office", choice)
        .await
        .unwrap();
    assert_eq!(actor.person_id, retry.person_id);
    assert_eq!(actor.mac_id, left.mac_id());
    assert_eq!(actor.person_name, "Alex");
    assert_eq!(read(&left, &ticket).await["name"], "Original");
    let background = field(
        &left,
        "{background_setting{value}}",
        json!({}),
        "background_setting",
    )
    .await;
    assert_eq!(background["value"], true);

    let grant = grant_join_numbers(left.database(), right.mac_id(), right.mac_id())
        .await
        .unwrap();
    accept_number_grant(right.database(), right.mac_id(), left.mac_id(), &grant)
        .await
        .unwrap();
    ticketry_board_sync::install(right.database(), right.mac_id())
        .await
        .unwrap();
    edit(&left, &ticket, Some("After activation"), None).await;
    sync(&left, &right, &mut BoardLink::new()).await;
    assert_eq!(read(&right, &ticket).await["name"], "After activation");
}
