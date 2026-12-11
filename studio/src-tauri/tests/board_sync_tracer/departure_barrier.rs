//! Admission keeps an unenrolled Mac from using a removed source.

use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, prepare_board_join_offer, remove_board_mac,
};

use super::{
    baseline, edit,
    join::{attempt_join, join},
    join_fence::{exchange, rounds, status},
    read, BoardBackend,
};

#[tokio::test]
async fn a_mac_that_joined_through_a_removed_mac_is_refused() {
    let (home, ticket, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let removed = BoardBackend::start(1_000).await;
    join(&home, &removed, &person).await;
    rounds(&home, &removed, 2).await;
    let joining = BoardBackend::start(1_500).await;
    let offer = prepare_board_join_offer(removed.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    assert!(remove_board_mac(home.database(), removed.mac_id())
        .await
        .unwrap());

    attempt_join(&removed, &joining, &offer.snapshot, &offer.numbers, person)
        .await
        .unwrap();
    rounds(&removed, &joining, 2).await;
    assert!(status(&joining).await.join.unwrap().completed);
    edit(
        &joining,
        &ticket,
        Some("An edit through the removed Mac"),
        None,
    )
    .await;

    let before = status(&home).await;
    let (home_result, _) = exchange(&home, &joining).await;
    assert!(home_result
        .unwrap_err()
        .to_string()
        .contains("joined through a removed Mac"));
    assert_eq!(status(&home).await, before);
    assert_eq!(read(&home, &ticket).await["name"], "Original");
}

// Protocol liveness: a source that left can never finish the join, so it
// greets its unenrolled joiner with `join_lapsed` before refusing. Otherwise
// the joiner would stay confined to a Mac that has left and
// `leave_after_lapsed_join` would never run.
#[tokio::test]
async fn a_joiner_whose_source_left_before_enrollment_is_not_stranded() {
    let (home, _, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let source = BoardBackend::start(1_000).await;
    join(&home, &source, &person).await;
    rounds(&home, &source, 2).await;
    let joining = BoardBackend::start(1_500).await;
    join(&source, &joining, &person).await;
    assert!(ticketry_work_management::leave_board(source.database())
        .await
        .unwrap());
    source
        .set_clock_millis(1_000 + 8 * 24 * 60 * 60 * 1_000)
        .await;

    let (_, from_source) = exchange(&source, &joining).await;
    assert!(from_source.is_err());
    let (_, from_home) = exchange(&home, &joining).await;
    let from_home = from_home.unwrap_err().to_string();
    let join = status(&joining).await.join.unwrap();
    assert!(
        join.lapsed && from_home.contains("This join expired. Join the board again."),
        "joiner is stranded behind a departed source: {join:?}; {from_home}"
    );
}

// The same liveness one hop further: a Mac that installed an offer from a
// joiner that never finished learns the lapse once that joiner has left.
#[tokio::test]
async fn a_mac_that_joined_through_an_unfinished_joiner_learns_when_that_join_lapses() {
    let (home, _, _) = baseline().await;
    let person = activate_board_sharing(
        home.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let source = BoardBackend::start(1_000).await;
    join(&home, &source, &person).await;
    rounds(&home, &source, 2).await;
    let joining = BoardBackend::start(1_500).await;
    join(&source, &joining, &person).await;
    let chained = BoardBackend::start(2_000).await;
    join(&joining, &chained, &person).await;
    assert!(!status(&joining).await.join.unwrap().completed);

    source
        .set_clock_millis(1_000 + 8 * 24 * 60 * 60 * 1_000)
        .await;
    let (_, from_source) = exchange(&source, &joining).await;
    assert!(from_source.is_err());
    assert!(status(&joining).await.join.unwrap().lapsed);
    ticketry_work_management::leave_after_lapsed_join(joining.database())
        .await
        .unwrap();
    assert!(
        ticketry_settings::has_departed(joining.database(), joining.mac_id())
            .await
            .unwrap()
    );

    let (_, from_joining) = exchange(&joining, &chained).await;
    assert!(from_joining
        .unwrap_err()
        .to_string()
        .contains("This join expired. Join the board again."));
    assert!(status(&chained).await.join.unwrap().lapsed);
}
