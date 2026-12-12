use std::path::Path;

use serde::Deserialize;
use tokio::io::{duplex, DuplexStream};

use crate::{
    pair_identity::write_hello, AcceptedBoardLink, JoinAttempts, LinkDirection,
    SessionVerifiedStream,
};

use super::*;

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Request {
    work_item_id: String,
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Outcome {
    run_id: String,
}

fn pairs(directory: &Path) -> EstablishedPair {
    let listener =
        EstablishedPair::new("listener".into(), "dialer".into(), [7; 32].into()).unwrap();
    listener.store(directory, "dialer-t3").unwrap();
    EstablishedPair::new("dialer".into(), "listener".into(), [7; 32].into()).unwrap()
}

async fn accept(
    stream: DuplexStream,
    directory: &Path,
) -> io::Result<AcceptedBoardLink<DuplexStream>> {
    SessionVerifiedStream {
        stream,
        direction: LinkDirection::Listener,
    }
    .accept_request_with_reverse(
        directory,
        "listener".into(),
        &JoinAttempts::new("listener-t3".into(), crate::BOARD_LINK_PORTS[0]).unwrap(),
        async |_, _| panic!("an enrolled command does not qualify for join"),
        async || panic!("an enrolled command does not load join preview"),
        async |_, _| -> io::Result<SessionVerifiedStream<DuplexStream>> {
            panic!("an enrolled command does not reverse dial")
        },
    )
    .await
}

#[tokio::test]
async fn typed_command_reaches_the_handler_with_the_proven_peer() {
    let directory = tempfile::tempdir().unwrap();
    let dialer = pairs(directory.path());
    let (outbound, inbound) = duplex(64);
    let (outbound, inbound) = futures_util::future::join(
        dialer.admit_dialer_for(outbound, "dialer-t3", PairOperation::Commands),
        accept(inbound, directory.path()),
    )
    .await;
    let outgoing = BoardCommandConnection(outbound.unwrap());
    assert_eq!(outgoing.peer_mac_id(), "listener");
    let AcceptedBoardLink::Commands(incoming) = inbound.unwrap() else {
        panic!("expected admitted command connection");
    };
    let message = Request {
        work_item_id: "work-item".into(),
    };
    let served = tokio::spawn(async move {
        incoming
            .serve(async |peer, request: Request| {
                assert_eq!(peer, "dialer");
                assert_eq!(request.work_item_id, "work-item");
                Ok(Outcome {
                    run_id: "run".into(),
                })
            })
            .await
    });
    let reply: Outcome = outgoing.request(&message).await.unwrap();
    served.await.unwrap().unwrap();
    assert_eq!(reply.run_id, "run");
}

#[tokio::test]
async fn a_sync_proof_cannot_authenticate_a_command_connection() {
    let directory = tempfile::tempdir().unwrap();
    let dialer = pairs(directory.path());
    let (mut outbound, inbound) = duplex(64);
    let (dialed, accepted) = futures_util::future::join(
        async {
            write_hello(
                &mut outbound,
                PairOperation::Commands,
                "dialer",
                "dialer-t3",
            )
            .await?;
            dialer
                .authenticate(SessionVerifiedStream {
                    stream: outbound,
                    direction: LinkDirection::Dialer,
                })
                .await
        },
        accept(inbound, directory.path()),
    )
    .await;
    assert!(dialed.is_err());
    assert!(matches!(accepted, Err(error) if error.kind() == ErrorKind::PermissionDenied));
}

#[tokio::test]
async fn a_peer_that_accepts_a_command_but_never_replies_times_out() {
    tokio::time::pause();
    let directory = tempfile::tempdir().unwrap();
    let dialer = pairs(directory.path());
    let (outbound, inbound) = duplex(64);
    let (outbound, inbound) = futures_util::future::join(
        dialer.admit_dialer_for(outbound, "dialer-t3", PairOperation::Commands),
        accept(inbound, directory.path()),
    )
    .await;
    let outgoing = BoardCommandConnection(outbound.unwrap());
    let AcceptedBoardLink::Commands(incoming) = inbound.unwrap() else {
        panic!("expected admitted command connection");
    };
    let (_, mut stream) = incoming.0.into_parts();
    let message = Request { work_item_id: "work-item".into() };
    let started = tokio::time::Instant::now();
    let (reply, received) = futures_util::future::join(
        outgoing.request::<_, Outcome>(&message),
        read_frame::<Request>(&mut stream, REQUEST),
    )
    .await;
    assert_eq!(received.unwrap(), message);
    assert_eq!(reply.unwrap_err().kind(), ErrorKind::TimedOut);
    assert!(
        (RESPONSE_TIMEOUT..=RESPONSE_TIMEOUT + Duration::from_millis(1))
            .contains(&started.elapsed())
    );
}

#[tokio::test]
async fn frames_refuse_invalid_envelopes_before_decoding_a_request() {
    for header in [
        [0, REQUEST, 0, 1],
        [WIRE_VERSION, RESPONSE, 0, 1],
        [WIRE_VERSION, REQUEST, 0, 0],
        [WIRE_VERSION, REQUEST, 64, 1],
    ] {
        let (mut outgoing, mut incoming) = duplex(4);
        outgoing.write_all(&header).await.unwrap();
        drop(outgoing);
        let error = read_frame::<Request>(&mut incoming, REQUEST)
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }
    let (mut outgoing, mut incoming) = duplex(MAX_FRAME_BYTES + 16);
    let message = "x".repeat(MAX_FRAME_BYTES);
    let error = write_frame(&mut outgoing, REQUEST, &message)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    drop(outgoing);
    assert_eq!(incoming.read(&mut [0]).await.unwrap(), 0);
}
