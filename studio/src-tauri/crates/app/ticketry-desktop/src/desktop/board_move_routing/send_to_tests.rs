//! Send to and Move here reach one fresh chat on the exact branch.

use std::sync::Arc;

use super::fake_t3::original_link;
use super::fixture::MovePair;
use crate::desktop::{
    board_commands::{
        move_code::{ConfirmedBy, ConfirmedMoveCode, MoveCodePermitStore, MoveCodeScope},
        move_links::{MoveLinks, MoveRoute, FAKE_LINKS},
        BoardCommand, BoardCommandOutcome,
    },
    board_move_command::MoveResult,
    board_move_source,
};

pub(super) fn permit(pair: &MovePair, confirmed_by: ConfirmedBy) -> ConfirmedMoveCode {
    ConfirmedMoveCode {
        scope: MoveCodeScope {
            operation_id: uuid::Uuid::new_v4().to_string(),
            task_id: pair.task.clone(),
            source_run_id: pair.source_run.clone(),
            requester_person_id: match confirmed_by {
                ConfirmedBy::Source => pair.desk.actor.person_id.clone(),
                ConfirmedBy::Destination => pair.laptop.actor.person_id.clone(),
            },
        },
        source_mac: pair.desk.actor.mac_id.clone(),
        source_environment: pair.desk.side.environment.clone(),
        destination_mac: pair.laptop.actor.mac_id.clone(),
        destination_environment: pair.laptop.side.environment.clone(),
        confirmed_by,
    }
}

/// The desk confirms Send to and runs the Move as its own Mac.
pub(super) async fn send_to(pair: &MovePair, permit: ConfirmedMoveCode) -> MoveResult {
    board_move_source::execute(pair.desk.side.runtime(), &pair.desk.actor.mac_id, permit).await
}

/// The laptop saves Move here and asks the desk to run it over the link.
pub(super) async fn move_here(pair: &MovePair, permit: ConfirmedMoveCode) -> MoveResult {
    MoveCodePermitStore::new(&pair.laptop.side.data_directory)
        .record_local_move_here(&permit)
        .unwrap();
    let route = MoveRoute {
        local_environment: &pair.laptop.side.environment,
        data_directory: &pair.laptop.side.data_directory,
        local_mac: &pair.laptop.actor.mac_id,
        peer_mac: &pair.desk.actor.mac_id,
    };
    match pair
        .links
        .request(route, &BoardCommand::ExecuteBoardMove(permit))
        .await
    {
        Ok(BoardCommandOutcome::BoardMove(result)) => result,
        _ => MoveResult::Pending,
    }
}

pub(super) async fn routed<T>(pair: &MovePair, test: impl std::future::Future<Output = T>) -> T {
    let links: Arc<dyn MoveLinks> = pair.links.clone();
    tokio::time::timeout(
        std::time::Duration::from_secs(90),
        FAKE_LINKS.scope(links, test),
    )
    .await
    .expect("the Move finishes or reports Pending without hanging")
}

/// The fresh chat runs on the laptop in a checkout of the exact branch, with
/// the source edit, and links back to the original chat.
pub(super) async fn assert_fresh_chat(pair: &MovePair, result: &MoveResult) -> String {
    let MoveResult::Moved {
        destination_run_id,
        destination_mac_id,
        ..
    } = result
    else {
        panic!("expected a finished Move, got {result:?}");
    };
    assert_eq!(destination_mac_id, &pair.laptop.actor.mac_id);
    assert_eq!(pair.laptop.starts(), 1, "exactly one fresh chat starts");
    let start = pair.laptop.chat.starts.lock().unwrap()[0].clone();
    assert_eq!(&start.agent_run_id, destination_run_id);
    assert!(start.prompt.contains(&original_link(
        &pair.desk.side.environment,
        &pair.source_thread
    )));
    let checkout = std::path::Path::new(&start.worktree_path);
    assert_eq!(
        super::fixture::git(checkout, &["rev-parse", "--abbrev-ref", "HEAD"]),
        pair.branch
    );
    assert_eq!(
        std::fs::read_to_string(checkout.join("moved.txt")).unwrap(),
        "work in progress\n"
    );
    let run = pair.run(&pair.laptop, destination_run_id).await.unwrap();
    assert_eq!(run.t3_environment_id.as_deref(), Some("laptop-t3"));
    assert!(run.t3_thread_id.unwrap().starts_with("fresh-"));
    assert_eq!(run.issue_id.replace('-', ""), pair.task.replace('-', ""));
    run.id
}

pub(super) fn edit_source(pair: &MovePair) {
    std::fs::write(pair.source_checkout.join("moved.txt"), "work in progress\n").unwrap();
    std::fs::write(pair.source_checkout.join(".env"), "SECRET=desk\n").unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_starts_one_fresh_chat_on_the_exact_branch_and_retires_the_original() {
    let pair = MovePair::start(true).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    let operation = permit.scope.operation_id.clone();
    let result = routed(&pair, send_to(&pair, permit)).await;
    let fresh = assert_fresh_chat(&pair, &result).await;
    assert!(matches!(
        result,
        MoveResult::Moved {
            source_retired: true,
            ..
        }
    ));
    let destination = pair.run(&pair.laptop, &fresh).await.unwrap();
    assert!(
        destination.workflow_chat,
        "the Workflow mark moves with the chat"
    );
    let source = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    assert!(source.ended_at.is_some(), "the original chat stops running");
    assert_eq!(source.status, "moved");
    let MoveResult::Moved {
        destination_run_id, ..
    } = &result
    else {
        unreachable!()
    };
    let operation = uuid::Uuid::parse_str(&operation).unwrap();
    let continued = ticketry_runs::board_chat_move_receipt(pair.laptop.board.database(), operation)
        .await
        .unwrap()
        .expect("the destination records the Move");
    assert_eq!(&continued.destination.run_id, destination_run_id);
    assert_eq!(
        continued.source.run_id, pair.source_run,
        "it names the run it continues"
    );
    assert_eq!(continued.source.mac_id, pair.desk.actor.mac_id);
    assert_eq!(source.t3_thread_id.as_deref(), Some("original-thread"));
    let checkout =
        std::path::Path::new(&pair.laptop.chat.starts.lock().unwrap()[0].worktree_path).to_owned();
    assert!(
        !checkout.join(".env").exists(),
        "ignored files stay on the desk"
    );
    assert_eq!(pair.links.sent("finish_move_destination"), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn move_here_starts_without_remote_launch_consent() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(false).await;
    edit_source(&pair);
    let result = routed(
        &pair,
        move_here(&pair, permit(&pair, ConfirmedBy::Destination)),
    )
    .await;
    let fresh = assert_fresh_chat(&pair, &result).await;
    assert!(!pair.run(&pair.laptop, &fresh).await.unwrap().workflow_chat);
}
