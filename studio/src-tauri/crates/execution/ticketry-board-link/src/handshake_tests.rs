use std::time::Duration;

use std::io::ErrorKind;

use futures_util::future::join;
use ring::hmac;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::{transcript, EstablishedPair, CHALLENGE_LEN, HANDSHAKE_TIMEOUT, PROOF_LEN, PROTOCOL};
use crate::{LinkDirection, SessionVerifiedStream};

const A: &str = "7fbd455b94994e3a8b907cb14dab7048";
const B: &str = "8605dd10b7d34ca9a34ea462ae5d0ce3";
const OTHER: &str = "2d8eadd871b6444fa2bb7a7206790d27";
const HELLO_LEN: usize = PROTOCOL.len() + CHALLENGE_LEN;

fn enrolled(local: &str, peer: &str, key: u8) -> EstablishedPair {
    EstablishedPair::new(local.into(), peer.into(), [key; 32].into()).unwrap()
}

// Test adapter boundary. Only this crate can construct the admitted stream.
fn admitted(stream: DuplexStream, direction: LinkDirection) -> SessionVerifiedStream<DuplexStream> {
    SessionVerifiedStream { stream, direction }
}

#[tokio::test]
async fn same_pair_authenticates_from_either_side_before_board_exchange() {
    let a = enrolled(A, B, 7);
    let b = enrolled(B, A, 7);
    for ((dialer, listener), (dialer_id, listener_id)) in [((&a, &b), (A, B)), ((&b, &a), (B, A))] {
        let (from, to) = duplex(16);
        let (dialed, accepted) = join(
            dialer.authenticate(admitted(from, LinkDirection::Dialer)),
            listener.authenticate(admitted(to, LinkDirection::Listener)),
        )
        .await;
        let (accepted_id, mut dialed) = dialed.unwrap().into_parts();
        let (dialed_id, mut accepted) = accepted.unwrap().into_parts();
        assert_eq!(accepted_id, listener_id);
        assert_eq!(dialed_id, dialer_id);
        dialed.write_all(b"board bytes").await.unwrap();
        let mut payload = [0; 11];
        accepted.read_exact(&mut payload).await.unwrap();
        assert_eq!(&payload, b"board bytes");
    }
}

#[tokio::test]
async fn mismatched_key_or_claimed_identity_produces_no_link_on_either_side() {
    let dialer = enrolled(A, B, 7);
    let wrong_key = enrolled(B, A, 9);
    let wrong_listener_id = enrolled(OTHER, A, 7);
    let wrong_dialer_id = enrolled(B, OTHER, 7);
    for listener in [&wrong_key, &wrong_listener_id, &wrong_dialer_id] {
        let (from, to) = duplex(64);
        let (dialed, accepted) = join(
            dialer.authenticate(admitted(from, LinkDirection::Dialer)),
            listener.authenticate(admitted(to, LinkDirection::Listener)),
        )
        .await;
        assert_eq!(accepted.err().unwrap().kind(), ErrorKind::PermissionDenied);
        assert_eq!(dialed.err().unwrap().kind(), ErrorKind::UnexpectedEof);
    }
}

#[tokio::test]
async fn unproven_payload_cannot_reach_board_exchange_or_receive_board_bytes() {
    let pair = enrolled(B, A, 7);
    let (mut from, to) = duplex(256);
    let (reply, accepted) = join(
        async {
            let mut hello = [0; HELLO_LEN];
            hello[..PROTOCOL.len()].copy_from_slice(PROTOCOL);
            from.write_all(&hello).await.unwrap();
            from.write_all(&[b'X'; PROOF_LEN * 2]).await.unwrap();
            from.shutdown().await.unwrap();
            let mut reply = Vec::new();
            from.read_to_end(&mut reply).await.unwrap();
            reply
        },
        pair.authenticate(admitted(to, LinkDirection::Listener)),
    )
    .await;
    assert_eq!(accepted.err().unwrap().kind(), ErrorKind::PermissionDenied);
    assert_eq!(reply.len(), HELLO_LEN);
    assert!(reply.starts_with(PROTOCOL));
}

#[tokio::test]
async fn dialer_proof_cannot_be_reflected_as_listener_proof() {
    let dialer = enrolled(A, B, 7);
    let (from, mut to) = duplex(64);
    let (dialed, ()) = join(
        dialer.authenticate(admitted(from, LinkDirection::Dialer)),
        async {
            let mut hello = [0; HELLO_LEN];
            to.read_exact(&mut hello).await.unwrap();
            to.write_all(&hello).await.unwrap();
            let mut proof = [0; PROOF_LEN];
            to.read_exact(&mut proof).await.unwrap();
            to.write_all(&proof).await.unwrap();
        },
    )
    .await;
    assert_eq!(dialed.err().unwrap().kind(), ErrorKind::PermissionDenied);
}

#[tokio::test]
async fn incomplete_handshake_expires_without_exposing_stream() {
    let pair = enrolled(B, A, 7);
    let (_from, to) = duplex(64);
    let limit = Duration::from_millis(100);
    let started = tokio::time::Instant::now();
    let result = pair
        .authenticate_within(
            admitted(to, LinkDirection::Listener),
            crate::pair_identity::PairOperation::Sync,
            limit,
        )
        .await;
    assert_eq!(result.err().unwrap().kind(), ErrorKind::TimedOut);
    assert!((limit..HANDSHAKE_TIMEOUT).contains(&started.elapsed()));
}

#[tokio::test]
async fn prior_proof_cannot_be_replayed_with_a_new_listener_challenge() {
    let pair = enrolled(B, A, 7);
    let mut dialer_hello = [0; HELLO_LEN];
    dialer_hello[..PROTOCOL.len()].copy_from_slice(PROTOCOL);
    let key = hmac::Key::new(hmac::HMAC_SHA256, &[7; 32]);

    let (mut from, to) = duplex(64);
    let (first, (first_hello, prior_proof)) = join(
        pair.authenticate(admitted(to, LinkDirection::Listener)),
        async {
            let mut listener_hello = [0; HELLO_LEN];
            from.write_all(&dialer_hello).await.unwrap();
            from.read_exact(&mut listener_hello).await.unwrap();
            let proof = hmac::sign(
                &key,
                &transcript(
                    crate::pair_identity::PairOperation::Sync,
                    A,
                    B,
                    &dialer_hello[PROTOCOL.len()..],
                    &listener_hello[PROTOCOL.len()..],
                ),
            );
            from.write_all(proof.as_ref()).await.unwrap();
            (listener_hello, proof)
        },
    )
    .await;
    assert!(first.is_ok());

    let (mut from, to) = duplex(64);
    let (second, second_hello) = join(
        pair.authenticate(admitted(to, LinkDirection::Listener)),
        async {
            let mut listener_hello = [0; HELLO_LEN];
            from.write_all(&dialer_hello).await.unwrap();
            from.read_exact(&mut listener_hello).await.unwrap();
            from.write_all(prior_proof.as_ref()).await.unwrap();
            listener_hello
        },
    )
    .await;
    assert_ne!(first_hello, second_hello);
    assert_eq!(second.err().unwrap().kind(), ErrorKind::PermissionDenied);
}
