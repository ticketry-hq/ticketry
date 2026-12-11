use super::*;

/// How `BoardTransport::dial` and `dial_admitted` wrap a linked-peer fault.
fn linked(error: LinkedPeerError) -> io::Error {
    io::Error::other(error)
}

#[test]
fn a_join_to_an_unreachable_mac_is_refused_with_a_plain_reason() {
    for error in [
        linked(LinkedPeerError::Unreachable),
        linked(LinkedPeerError::TunnelFailed),
        linked(LinkedPeerError::TunnelTimedOut),
        io::Error::new(ErrorKind::TimedOut, "Board listener did not answer"),
        io::Error::new(ErrorKind::NotConnected, "Board Mac is unreachable"),
    ] {
        assert_eq!(join_refusal(error), UNREACHABLE);
    }
}

#[test]
fn a_join_to_a_mac_that_is_not_sharing_is_refused_with_a_plain_reason() {
    // No Board listener answers on any port: sharing is off or Ticketry is closed.
    let refused = io::Error::new(
        ErrorKind::ConnectionRefused,
        LinkedPeerError::NoBoardListener,
    );
    assert_eq!(join_refusal(refused), NOT_SHARING);
}

#[test]
fn a_refusal_the_other_mac_explained_keeps_its_own_words() {
    // A listening Mac with sharing off answers with the Enrollment refusal.
    let explained = "The other Mac refused the Board join. Check Board sharing on that Mac.";
    let refused = io::Error::new(ErrorKind::PermissionDenied, explained);
    assert_eq!(join_refusal(refused), explained);
    assert_eq!(
        join_refusal(linked(LinkedPeerError::PreviewDisabled)),
        "Enable the Preview tunnel in T3 Code on the other Mac."
    );
}

#[test]
fn a_join_held_back_by_local_work_is_refused_with_a_plain_reason() {
    use ticketry_work_management::BoardJoinRefusal;

    let live_run = join_failure(BoardJoinError::Refused(BoardJoinRefusal::LiveRun));
    assert_eq!(live_run, "End live runs on this Mac before joining a board.");
    let pending = join_failure(BoardJoinError::Refused(BoardJoinRefusal::PendingWork));
    assert_eq!(
        pending,
        "Wait for this Mac's pending run or workspace actions before joining a board."
    );
    for reason in [&live_run, &pending] {
        assert!(!reason.contains("Custom Error"), "{reason}");
    }
}

#[test]
fn a_database_fault_during_a_join_keeps_its_own_words() {
    let fault = sea_orm::DbErr::Custom("The completed join has no Board Mac association.".into());
    let expected = fault.to_string();
    assert_eq!(join_failure(BoardJoinError::Database(fault)), expected);
}

#[test]
fn plain_reasons_are_whole_sentences() {
    use ticketry_work_management::BoardJoinRefusal;

    let local = [BoardJoinRefusal::LiveRun, BoardJoinRefusal::PendingWork].map(|r| r.reason());
    for reason in [UNREACHABLE, NOT_SHARING].into_iter().chain(local) {
        assert!(reason.starts_with(|c: char| c.is_uppercase()));
        assert!(reason.ends_with('.'));
        assert!(!reason.contains("T3") && !reason.contains("listener"));
    }
}

/// The serving side admits a join only while this Mac shares an active board;
/// otherwise the joiner receives the Enrollment refusal above.
#[tokio::test]
async fn a_mac_shares_only_while_its_board_identity_is_active() {
    use sea_orm::{ConnectionTrait, Database, TransactionTrait};

    use crate::desktop::board_transport::is_sharing;

    let database = Database::connect("sqlite::memory:").await.unwrap();
    ticketry_settings::install_board_people_schema(&database)
        .await
        .unwrap();
    ticketry_settings::install_board_membership_schema(&database)
        .await
        .unwrap();
    assert!(!is_sharing(&database, "here").await.unwrap());

    database
        .execute_unprepared(
            "INSERT INTO board_people VALUES ('person', 'Person');
             INSERT INTO board_macs VALUES ('here', 'Here', 'person');",
        )
        .await
        .unwrap();
    let transaction = database.begin().await.unwrap();
    ticketry_settings::initialize_board_mac_identity(&transaction, "here")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert!(is_sharing(&database, "here").await.unwrap());
    assert!(!is_sharing(&database, "someone-else").await.unwrap());

    database
        .execute_unprepared(
            "INSERT INTO board_mac_departures VALUES ('left', 'here', 'here', 'leave');",
        )
        .await
        .unwrap();
    assert!(!is_sharing(&database, "here").await.unwrap());
}
