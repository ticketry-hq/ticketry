use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use futures_util::future::join;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::{offer, prepare, AcceptedBoardLink};
use crate::{
    pair_identity::{write_hello, write_id, PairOperation},
    sender_proof::answer_sender_proof,
    sender_proof_test_support::reverse_for,
    EstablishedPair, JoinAttempts, JoinPreviewPerson, LinkDirection, SessionVerifiedStream,
    BOARD_LINK_PORTS,
};

const JOINER: &str = "joiner";
const SOURCE: &str = "source";
const JOINER_T3: &str = "joiner-t3";
const SOURCE_T3: &str = "source-t3";

fn prepare_joiner(directory: &Path) -> EstablishedPair {
    prepare(
        directory,
        JOINER.into(),
        SOURCE.into(),
        JOINER_T3,
        SOURCE_T3,
    )
    .unwrap()
}

fn admitted(stream: DuplexStream, direction: LinkDirection) -> SessionVerifiedStream<DuplexStream> {
    SessionVerifiedStream { stream, direction }
}

async fn unexpected_preview() -> std::io::Result<Vec<JoinPreviewPerson>> {
    panic!("sync and enrollment must not load preview data")
}

async fn qualifies(peer: &str, environment: &str) -> bool {
    peer == JOINER && environment == JOINER_T3
}

#[tokio::test]
async fn enrollment_retries_the_durable_key_after_a_lost_response_and_then_reconnects() {
    let joiner_dir = tempfile::tempdir().unwrap();
    let source_dir = tempfile::tempdir().unwrap();
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    let first = prepare_joiner(joiner_dir.path());

    let (mut outbound, inbound) = duplex(64);
    let incoming = admitted(inbound, LinkDirection::Listener);
    let ((), lost) = join(
        async {
            write_hello(&mut outbound, PairOperation::Enroll, JOINER, JOINER_T3)
                .await
                .unwrap();
            write_id(&mut outbound, SOURCE).await.unwrap();
            answer_sender_proof(&mut outbound, &attempts, SOURCE_T3)
                .await
                .unwrap();
            outbound.write_all(&*first.key).await.unwrap();
            drop(outbound);
            // Drop the wire after the offer, before the join response arrives.
        },
        incoming.accept_request_with_reverse(
            source_dir.path(),
            SOURCE.into(),
            &source_attempts,
            qualifies,
            unexpected_preview,
            async |_, _| reverse_for(attempts.clone()),
        ),
    )
    .await;
    assert_eq!(lost.err().unwrap().kind(), ErrorKind::UnexpectedEof);
    assert!(
        EstablishedPair::load(source_dir.path(), SOURCE.into(), JOINER.into(), JOINER_T3)
            .unwrap()
            .is_some()
    );

    let retry = prepare_joiner(joiner_dir.path());
    let (outbound, inbound) = duplex(64);
    let incoming = admitted(inbound, LinkDirection::Listener);
    let (dialed, accepted) = join(
        offer(
            &retry,
            admitted(outbound, LinkDirection::Dialer),
            JOINER_T3,
            &attempts,
            SOURCE_T3,
        ),
        incoming.accept_request_with_reverse(
            source_dir.path(),
            SOURCE.into(),
            &source_attempts,
            qualifies,
            unexpected_preview,
            async |_, _| reverse_for(attempts.clone()),
        ),
    )
    .await;
    let (source, mut outgoing) = dialed.unwrap().into_parts();
    let AcceptedBoardLink::Enrollment(join_link) = accepted.unwrap() else {
        panic!("enrollment should use the join exchange");
    };
    let (joiner, mut incoming) = join_link.into_parts();
    assert_eq!(source, SOURCE);
    assert_eq!(joiner, JOINER);
    outgoing.write_all(b"request").await.unwrap();
    let mut request = [0; 7];
    incoming.read_exact(&mut request).await.unwrap();
    assert_eq!(&request, b"request");

    let pair = EstablishedPair::load(joiner_dir.path(), JOINER.into(), SOURCE.into(), SOURCE_T3)
        .unwrap()
        .unwrap();
    let (outbound, inbound) = duplex(64);
    let incoming = admitted(inbound, LinkDirection::Listener);
    let (dialed, accepted) = join(
        pair.admit_dialer(outbound, JOINER_T3),
        incoming.accept_request_with_reverse(
            source_dir.path(),
            SOURCE.into(),
            &source_attempts,
            async |_, _| panic!("established sync must not run enrollment eligibility"),
            unexpected_preview,
            async |_, _| reverse_for(attempts.clone()),
        ),
    )
    .await;
    assert_eq!(dialed.unwrap().into_parts().0, SOURCE);
    let AcceptedBoardLink::Enrolled(link) = accepted.unwrap() else {
        panic!("normal sync should use the established link");
    };
    assert_eq!(link.into_parts().0, JOINER);
}

#[tokio::test]
async fn refused_claim_cannot_create_a_key_or_release_board_bytes() {
    let source_dir = tempfile::tempdir().unwrap();
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    let (mut outbound, inbound) = duplex(64);
    let incoming = admitted(inbound, LinkDirection::Listener);
    let (response, received) = join(
        async move {
            write_hello(&mut outbound, PairOperation::Enroll, JOINER, JOINER_T3)
                .await
                .unwrap();
            write_id(&mut outbound, SOURCE).await.unwrap();
            outbound.write_all(&[7; 32]).await.unwrap();
            outbound.write_all(b"early").await.unwrap();
            let mut response = Vec::new();
            outbound.read_to_end(&mut response).await.unwrap();
            response
        },
        incoming.accept_request_with_reverse(
            source_dir.path(),
            SOURCE.into(),
            &source_attempts,
            async |peer, environment| {
                assert_eq!(peer, JOINER);
                assert_eq!(environment, JOINER_T3);
                false
            },
            unexpected_preview,
            async |_, _| reverse_for(attempts.clone()),
        ),
    )
    .await;
    assert_eq!(received.err().unwrap().kind(), ErrorKind::PermissionDenied);
    assert_eq!(response, [crate::sender_proof::JoinRefusal::Enrollment as u8]);
    assert_eq!(source_dir.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
async fn wrong_destination_key_or_environment_never_replaces_an_enrollment() {
    let source_dir = tempfile::tempdir().unwrap();
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    EstablishedPair::new(SOURCE.into(), JOINER.into(), [7; 32].into())
        .unwrap()
        .store(source_dir.path(), JOINER_T3)
        .unwrap();

    for (destination, env, key, error) in [
        ("another-mac", JOINER_T3, 7, ErrorKind::PermissionDenied),
        (SOURCE, "another-t3", 7, ErrorKind::PermissionDenied),
        (SOURCE, JOINER_T3, 8, ErrorKind::AlreadyExists),
    ] {
        let offer_pair =
            EstablishedPair::new(JOINER.into(), destination.into(), [key; 32].into()).unwrap();
        let (outbound, inbound) = duplex(64);
        let incoming = admitted(inbound, LinkDirection::Listener);
        let (dialed, received) = join(
            offer(
                &offer_pair,
                admitted(outbound, LinkDirection::Dialer),
                env,
                &attempts,
                SOURCE_T3,
            ),
            incoming.accept_request_with_reverse(
                source_dir.path(),
                SOURCE.into(),
                &source_attempts,
                async |_, _| true,
                unexpected_preview,
                async |_, _| reverse_for(attempts.clone()),
            ),
        )
        .await;
        assert!(dialed.is_err());
        assert_eq!(received.err().unwrap().kind(), error);
    }

    let enrolled = EstablishedPair::new(JOINER.into(), SOURCE.into(), [7; 32].into()).unwrap();
    let (outgoing, incoming) = duplex(64);
    let (dialed, received) = join(
        enrolled.admit_dialer(outgoing, JOINER_T3),
        admitted(incoming, LinkDirection::Listener)
            .accept_enrolled(source_dir.path(), SOURCE.into()),
    )
    .await;
    assert!(dialed.is_ok());
    assert!(received.is_ok());
}
