//! Protocol 13 retains the earliest offer fence until enrollment or lapse.

use sea_orm::DbErr;
use ticketry_board_sync::{
    board_journal_status, BoardBlobStore, BoardJournalStatus, JournalWaitReason,
};
use ticketry_documents::DocumentsService;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, prepare_board_join_identity,
    prepare_board_join_offer, JoinBoardRequest,
};
use tokio::io::DuplexStream;

use super::{
    baseline,
    board_people::set_prompt,
    edit,
    join::{attempt_join, join},
    read, sync, BoardBackend, BoardLink,
};

const EIGHT_DAYS_MS: i64 = 8 * 24 * 60 * 60 * 1_000;

async fn pair() -> (BoardBackend, BoardBackend, String, String) {
    let (source, ticket, _) = baseline().await;
    let actor = activate_board_sharing(
        source.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let peer = BoardBackend::start(1_000).await;
    join(&source, &peer, &actor.person_id).await;
    rounds(&source, &peer, 3).await;
    (source, peer, actor.person_id, ticket)
}

pub(super) async fn rounds(a: &BoardBackend, b: &BoardBackend, count: usize) {
    let mut link = BoardLink::new();
    for _ in 0..count {
        sync(a, b, &mut link).await;
    }
}

pub(super) async fn status(board: &BoardBackend) -> BoardJournalStatus {
    board_journal_status(board.database()).await.unwrap()
}

fn waiting_for(
    status: &BoardJournalStatus,
    mac: &BoardBackend,
    reason: &JournalWaitReason,
) -> bool {
    status
        .waiting_on
        .iter()
        .any(|wait| wait.mac_id == mac.mac_id() && &wait.reason == reason)
}

#[tokio::test]
async fn a_released_join_fence_reaches_the_deleting_mac_on_an_idle_link() {
    let (home, source, person, _) = pair().await;
    let joining = BoardBackend::start(1_500).await;
    let offer = prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    set_prompt(&home, "Unsettled by the offer").await;
    rounds(&home, &source, 3).await;
    assert!(waiting_for(
        &status(&home).await,
        &source,
        &JournalWaitReason::NotAcknowledged
    ));

    attempt_join(&source, &joining, &offer.snapshot, &offer.numbers, person)
        .await
        .unwrap();
    rounds(&source, &joining, 2).await;
    rounds(&home, &source, 2).await;
    let before = status(&home).await;
    assert!(waiting_for(
        &before,
        &source,
        &JournalWaitReason::NotAcknowledged
    ));
    rounds(&home, &source, 1).await;
    let after = status(&home).await;
    assert_eq!(before.held_changes, after.held_changes, "the link was idle");
    assert!(
        !after
            .waiting_on
            .iter()
            .any(|wait| wait.mac_id == source.mac_id()),
        "{after:?}"
    );
    assert!(waiting_for(
        &after,
        &joining,
        &JournalWaitReason::NotAcknowledged
    ));
}

#[tokio::test]
async fn an_abandoned_join_offer_lapses_and_reclamation_resumes() {
    let (home, source, _, _) = pair().await;
    let joining = BoardBackend::start(1_500).await;
    prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    set_prompt(&home, "Superseded while the join is pending").await;
    set_prompt(&home, "Current value").await;
    rounds(&home, &source, 4).await;
    let pending = JournalWaitReason::PendingJoin {
        joiner: joining.mac_id().to_owned(),
    };
    assert!(waiting_for(&status(&source).await, &source, &pending));
    let held = status(&home).await.held_changes;

    source.set_clock_millis(1_000 + EIGHT_DAYS_MS).await;
    rounds(&home, &source, 1).await;
    assert!(!waiting_for(&status(&source).await, &source, &pending));
    rounds(&home, &source, 3).await;
    assert!(status(&home).await.held_changes < held);
}

#[tokio::test]
async fn a_lapsed_joiner_is_refused_and_a_new_offer_works() {
    let (_home, source, person, ticket) = pair().await;
    let joining = BoardBackend::start(1_500).await;
    let old = prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    attempt_join(
        &source,
        &joining,
        &old.snapshot,
        &old.numbers,
        person.clone(),
    )
    .await
    .unwrap();
    edit(&joining, &ticket, Some("This edit must stay local"), None).await;

    source.set_clock_millis(1_000 + EIGHT_DAYS_MS).await;
    // The source has had no round to sweep its pin since the deadline passed.
    let renewed = prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    let generation = |offer: &ticketry_work_management::BoardJoinOffer| {
        serde_json::to_value(&offer.snapshot).unwrap()["offer_generation"].clone()
    };
    assert_ne!(generation(&old), generation(&renewed));

    let (left, right) = tokio::io::duplex(4096);
    let (source_result, join_result) = bounded(async {
        tokio::join!(
            workspace_round(&source, joining.mac_id(), left),
            workspace_round(&joining, source.mac_id(), right)
        )
    })
    .await;
    for result in [source_result, join_result] {
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("This join expired. Join the board again."));
    }
    assert!(status(&joining).await.join.unwrap().lapsed);
    assert!(
        ticketry_settings::has_departed(joining.database(), joining.mac_id())
            .await
            .unwrap()
    );
    assert_eq!(read(&source, &ticket).await["name"], "Original");

    let fresh_identity = prepare_board_join_identity(joining.database(), source.mac_id())
        .await
        .unwrap();
    assert_ne!(fresh_identity, joining.mac_id());
    let fresh = prepare_board_join_offer(source.database(), &fresh_identity, &fresh_identity)
        .await
        .unwrap();
    join_shared_board(
        joining.database(),
        JoinBoardRequest {
            data_directory: joining.data_directory(),
            joining_mac_id: &fresh_identity,
            authenticated_peer: source.mac_id(),
            snapshot: &fresh.snapshot,
            numbers: &fresh.numbers,
            mac_name: "Rejoining Mac",
            person: BoardPersonChoice::Existing(person),
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
        },
    )
    .await
    .unwrap();
    edit(&source, &ticket, Some("A current shared edit"), None).await;
    for _ in 0..2 {
        let (left, right) = tokio::io::duplex(4096);
        bounded(async {
            tokio::try_join!(
                workspace_round(&source, &fresh_identity, left),
                workspace_round(&joining, source.mac_id(), right)
            )
        })
        .await
        .unwrap();
    }
    let join = status(&joining).await.join.unwrap();
    assert!(join.completed && !join.lapsed);
    assert_eq!(
        read(&joining, &ticket).await["name"],
        "A current shared edit"
    );
}

/// No re-offer: the source's own Hello reports the lapse, first from the
/// deadline alone and then from the pin a later round swept.
#[tokio::test]
async fn an_unrenewed_offer_lapses_and_the_source_refuses_its_joiner() {
    let (home, source, person, ticket) = pair().await;
    let mut joiners = Vec::new();
    for clock in [1_500, 1_600] {
        let joining = BoardBackend::start(clock).await;
        let offer = prepare_board_join_offer(source.database(), joining.mac_id(), joining.mac_id())
            .await
            .unwrap();
        attempt_join(
            &source,
            &joining,
            &offer.snapshot,
            &offer.numbers,
            person.clone(),
        )
        .await
        .unwrap();
        edit(&joining, &ticket, Some("This edit must stay local"), None).await;
        joiners.push(joining);
    }
    source.set_clock_millis(1_000 + EIGHT_DAYS_MS).await;

    for (index, joining) in joiners.iter().enumerate() {
        let pending = JournalWaitReason::PendingJoin {
            joiner: joining.mac_id().to_owned(),
        };
        // The first joiner meets an unswept pin past its deadline; a
        // home round then sweeps the second joiner's pin to lapsed.
        assert_eq!(
            waiting_for(&status(&source).await, &source, &pending),
            index == 0
        );
        let (source_result, join_result) = exchange(&source, joining).await;
        for result in [source_result, join_result] {
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains("This join expired. Join the board again."),
                "{error}"
            );
        }
        assert!(status(joining).await.join.unwrap().lapsed);
        assert_eq!(read(&source, &ticket).await["name"], "Original");
        rounds(&home, &source, 1).await;
    }
}

#[tokio::test]
async fn a_new_mac_finishes_joining_through_its_source_first() {
    let (home, source, person, ticket) = pair().await;
    let joining = BoardBackend::start(1_500).await;
    join(&source, &joining, &person).await;
    edit(&joining, &ticket, Some("Joined edit"), None).await;
    let (_, result) = exchange(&home, &joining).await;
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("Finish joining through New Mac first"));
    rounds(&source, &joining, 1).await;
    assert!(!status(&joining).await.join.unwrap().completed);
    let (_, result) = exchange(&home, &joining).await;
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("Finish joining through"));
    rounds(&source, &joining, 1).await;
    assert!(status(&joining).await.join.unwrap().completed);
    rounds(&home, &joining, 1).await;
    assert_eq!(read(&home, &ticket).await["name"], "Joined edit");
}

pub(super) async fn exchange(
    a: &BoardBackend,
    b: &BoardBackend,
) -> (Result<(), DbErr>, Result<(), DbErr>) {
    let (mut left, mut right) = tokio::io::duplex(4096);
    bounded(async {
        tokio::join!(
            async move {
                ticketry_board_sync::synchronize(a.database(), &a.events(), b.mac_id(), &mut left)
                    .await
            },
            async move {
                ticketry_board_sync::synchronize(b.database(), &b.events(), a.mac_id(), &mut right)
                    .await
            },
        )
    })
    .await
}

async fn workspace_round(
    board: &BoardBackend,
    peer: &str,
    mut stream: DuplexStream,
) -> Result<(), DbErr> {
    ticketry_workspace_runtime::synchronize_board_workspace(
        board.database(),
        &board.events(),
        &DocumentsService::new(board.database().clone()),
        &BoardBlobStore::new(board.data_directory()),
        peer,
        &mut stream,
    )
    .await
}

async fn bounded<F: std::future::Future>(future: F) -> F::Output {
    tokio::time::timeout(std::time::Duration::from_secs(5), future)
        .await
        .unwrap()
}
