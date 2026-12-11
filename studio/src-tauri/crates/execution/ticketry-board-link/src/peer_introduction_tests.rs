use std::{io, path::Path, sync::Arc};

use futures_util::future::join;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::{offer_introduction, verify_recipient};
use crate::{
    sender_proof_test_support::reverse_for, AcceptedBoardLink, BoardPeerIdentity,
    BoardPeerIntroduction, EstablishedPair, JoinAttempts, JoinPreviewPerson, LinkDirection,
    SessionVerifiedStream, BOARD_LINK_PORTS,
};

const A: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "sponsor",
    environment_id: "sponsor-t3",
};
const B: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "recipient",
    environment_id: "recipient-t3",
};
const C: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "candidate",
    environment_id: "candidate-t3",
};

fn paired(directory: &Path, local: BoardPeerIdentity<'_>, peer: BoardPeerIdentity<'_>, key: u8) {
    EstablishedPair::new(local.mac_id.into(), peer.mac_id.into(), [key; 32].into())
        .unwrap()
        .store(directory, peer.environment_id)
        .unwrap();
}

fn admitted(stream: DuplexStream, direction: LinkDirection) -> SessionVerifiedStream<DuplexStream> {
    SessionVerifiedStream { stream, direction }
}

async fn unexpected_preview() -> io::Result<Vec<JoinPreviewPerson>> {
    panic!("an active-peer introduction must never load a join preview")
}

struct Introductions {
    recipient_dir: tempfile::TempDir,
    candidate_dir: tempfile::TempDir,
    recipient_tag: [u8; 32],
    candidate_tag: [u8; 32],
}

fn introductions() -> Introductions {
    let issuer_dir = tempfile::tempdir().unwrap();
    let recipient_dir = tempfile::tempdir().unwrap();
    let candidate_dir = tempfile::tempdir().unwrap();
    paired(issuer_dir.path(), A, B, 7);
    paired(recipient_dir.path(), B, A, 7);
    paired(issuer_dir.path(), A, C, 9);
    paired(candidate_dir.path(), C, A, 9);
    let recipient_tag = EstablishedPair::issue_introduction(issuer_dir.path(), A, B, C).unwrap();
    let candidate_tag = EstablishedPair::issue_introduction(issuer_dir.path(), A, C, B).unwrap();
    Introductions {
        recipient_dir,
        candidate_dir,
        recipient_tag,
        candidate_tag,
    }
    // The issuer's directory is gone and no issuer process participates.
}

#[tokio::test]
async fn introduced_peers_authenticate_and_reconnect_without_the_issuer() {
    let issued = introductions();
    let attempts =
        Arc::new(JoinAttempts::new(C.environment_id.into(), BOARD_LINK_PORTS[0]).unwrap());
    let recipient_attempts =
        JoinAttempts::new(B.environment_id.into(), BOARD_LINK_PORTS[1]).unwrap();

    for _ in 0..2 {
        let introduction = BoardPeerIntroduction {
            issuer: A,
            recipient: B,
            candidate: C,
            tag: &issued.recipient_tag,
        };
        verify_recipient(
            issued.candidate_dir.path(),
            &introduction,
            &issued.candidate_tag,
        )
        .unwrap();
        let (outbound, inbound) = duplex(64);
        let (dialed, accepted) = join(
            offer_introduction(
                issued.candidate_dir.path(),
                introduction,
                admitted(outbound, LinkDirection::Dialer),
                &attempts,
            ),
            admitted(inbound, LinkDirection::Listener)
                .accept_request_with_reverse_and_introductions(
                    issued.recipient_dir.path(),
                    B.mac_id.into(),
                    &recipient_attempts,
                    async |mac, environment| mac == C.mac_id && environment == C.environment_id,
                    unexpected_preview,
                    async |environment, port| {
                        assert_eq!(environment, C.environment_id);
                        assert_eq!(port, BOARD_LINK_PORTS[0]);
                        reverse_for(attempts.clone())
                    },
                    async |intro| {
                        assert_eq!(intro.issuer.mac_id, A.mac_id);
                        assert_eq!(intro.issuer.environment_id, A.environment_id);
                        assert_eq!(intro.recipient.mac_id, B.mac_id);
                        assert_eq!(intro.recipient.environment_id, B.environment_id);
                        assert_eq!(intro.candidate.mac_id, C.mac_id);
                        assert_eq!(intro.candidate.environment_id, C.environment_id);
                        assert_eq!(intro.tag, &issued.recipient_tag);
                        true
                    },
                ),
        )
        .await;
        let AcceptedBoardLink::Enrolled(accepted) = accepted.unwrap() else {
            panic!("an introduced peer must enter ordinary sync");
        };
        let (peer_b, mut sender) = dialed.unwrap().into_parts();
        let (peer_c, mut receiver) = accepted.into_parts();
        assert_eq!(peer_b, B.mac_id);
        assert_eq!(peer_c, C.mac_id);
        sender.write_u8(42).await.unwrap();
        assert_eq!(receiver.read_u8().await.unwrap(), 42);
    }

    let pair = EstablishedPair::load(
        issued.candidate_dir.path(),
        C.mac_id.into(),
        B.mac_id.into(),
        B.environment_id,
    )
    .unwrap()
    .unwrap();
    let (outbound, inbound) = duplex(64);
    let (dialed, accepted) = join(
        pair.admit_dialer(outbound, C.environment_id),
        admitted(inbound, LinkDirection::Listener)
            .accept_enrolled(issued.recipient_dir.path(), B.mac_id.into()),
    )
    .await;
    assert_eq!(dialed.unwrap().peer_mac_id(), B.mac_id);
    assert_eq!(accepted.unwrap().peer_mac_id(), C.mac_id);
}

#[tokio::test]
async fn invalid_or_disallowed_introduction_cannot_reach_reverse_dial_or_save_a_pair() {
    let issued = introductions();
    let attempts = JoinAttempts::new(C.environment_id.into(), BOARD_LINK_PORTS[0]).unwrap();
    let recipient_attempts =
        JoinAttempts::new(B.environment_id.into(), BOARD_LINK_PORTS[1]).unwrap();
    let mut forged = issued.recipient_tag;
    forged[0] ^= 1;

    for (tag, valid) in [(&forged, false), (&issued.recipient_tag, true)] {
        let introduction = BoardPeerIntroduction {
            issuer: A,
            recipient: B,
            candidate: C,
            tag,
        };
        verify_recipient(
            issued.candidate_dir.path(),
            &introduction,
            &issued.candidate_tag,
        )
        .unwrap();
        let (outbound, inbound) = duplex(64);
        let (dialed, accepted) = join(
            offer_introduction(
                issued.candidate_dir.path(),
                introduction,
                admitted(outbound, LinkDirection::Dialer),
                &attempts,
            ),
            admitted(inbound, LinkDirection::Listener)
                .accept_request_with_reverse_and_introductions(
                    issued.recipient_dir.path(),
                    B.mac_id.into(),
                    &recipient_attempts,
                    async |_, _| true,
                    unexpected_preview,
                    async |_, _| -> io::Result<SessionVerifiedStream<DuplexStream>> {
                        panic!("unadmitted introduction tried to dial the candidate");
                    },
                    async |_| {
                        assert!(valid, "invalid tag reached the eligibility callback");
                        false
                    },
                ),
        )
        .await;
        assert!(dialed.is_err());
        assert_eq!(
            accepted.err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(
            EstablishedPair::peer_environment(issued.recipient_dir.path(), B.mac_id, C.mac_id)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn the_initiator_requires_a_reciprocal_tag_for_its_expected_recipient() {
    let issued = introductions();
    let introduction = BoardPeerIntroduction {
        issuer: A,
        recipient: BoardPeerIdentity {
            environment_id: "different-t3",
            ..B
        },
        candidate: C,
        tag: &issued.recipient_tag,
    };
    assert_eq!(
        verify_recipient(
            issued.candidate_dir.path(),
            &introduction,
            &issued.candidate_tag
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::PermissionDenied,
    );
    assert!(
        EstablishedPair::peer_environment(issued.candidate_dir.path(), C.mac_id, B.mac_id)
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn simultaneous_introductions_converge_on_one_durable_pair() {
    let issued = introductions();
    let candidate_attempts =
        Arc::new(JoinAttempts::new(C.environment_id.into(), BOARD_LINK_PORTS[0]).unwrap());
    let recipient_attempts =
        Arc::new(JoinAttempts::new(B.environment_id.into(), BOARD_LINK_PORTS[1]).unwrap());

    async fn introduce(
        sponsor: BoardPeerIdentity<'_>,
        sender: BoardPeerIdentity<'_>,
        receiver: BoardPeerIdentity<'_>,
        sender_dir: &Path,
        receiver_dir: &Path,
        sender_attempts: Arc<JoinAttempts>,
        receiver_attempts: &JoinAttempts,
        sender_tag: &[u8; 32],
        receiver_tag: &[u8; 32],
    ) {
        let introduction = BoardPeerIntroduction {
            issuer: sponsor,
            recipient: receiver,
            candidate: sender,
            tag: receiver_tag,
        };
        verify_recipient(sender_dir, &introduction, sender_tag).unwrap();
        let (outbound, inbound) = duplex(64);
        let (dialed, accepted) = join(
            offer_introduction(
                sender_dir,
                introduction,
                admitted(outbound, LinkDirection::Dialer),
                &sender_attempts,
            ),
            admitted(inbound, LinkDirection::Listener)
                .accept_request_with_reverse_and_introductions(
                    receiver_dir,
                    receiver.mac_id.into(),
                    receiver_attempts,
                    async |mac, environment| {
                        mac == sender.mac_id && environment == sender.environment_id
                    },
                    unexpected_preview,
                    async |_, _| reverse_for(sender_attempts.clone()),
                    async |_| true,
                ),
        )
        .await;
        assert_eq!(dialed.unwrap().peer_mac_id(), receiver.mac_id);
        let AcceptedBoardLink::Enrolled(accepted) = accepted.unwrap() else {
            panic!("introduced pair must open a sync link");
        };
        assert_eq!(accepted.peer_mac_id(), sender.mac_id);
    }

    join(
        introduce(
            A,
            C,
            B,
            issued.candidate_dir.path(),
            issued.recipient_dir.path(),
            candidate_attempts.clone(),
            &recipient_attempts,
            &issued.candidate_tag,
            &issued.recipient_tag,
        ),
        introduce(
            A,
            B,
            C,
            issued.recipient_dir.path(),
            issued.candidate_dir.path(),
            recipient_attempts.clone(),
            &candidate_attempts,
            &issued.recipient_tag,
            &issued.candidate_tag,
        ),
    )
    .await;
}
