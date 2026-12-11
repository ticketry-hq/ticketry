use std::{io::ErrorKind, sync::Arc};

use futures_util::future::join;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

use super::{request_preview, JoinPreviewPerson, MAX_PEOPLE};
use crate::{
    pair_identity::{write_id, PairOperation},
    sender_proof::{verify_sender, JoinRefusal},
    sender_proof_test_support::reverse_for,
    AcceptedBoardLink, JoinAttempts, LinkDirection, SessionVerifiedStream, BOARD_LINK_PORTS,
};

const JOINER: &str = "joiner";
const JOINER_T3: &str = "joiner-t3";
const SOURCE: &str = "source";
const SOURCE_T3: &str = "source-t3";

#[tokio::test]
async fn eligible_preview_returns_existing_people_and_closes_without_creating_a_key() {
    let directory = tempfile::tempdir().unwrap();
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    let (dialer, listener) = duplex(16);
    let (preview, accepted) = join(
        request_preview(
            SessionVerifiedStream {
                stream: dialer,
                direction: LinkDirection::Dialer,
            },
            JOINER,
            JOINER_T3,
            &attempts,
            SOURCE_T3,
        ),
        SessionVerifiedStream {
            stream: listener,
            direction: LinkDirection::Listener,
        }
        .accept_request_with_reverse(
            directory.path(),
            SOURCE.into(),
            &source_attempts,
            async |peer, environment| peer == JOINER && environment == JOINER_T3,
            async || {
                Ok(vec![
                    JoinPreviewPerson {
                        id: "person_1".into(),
                        name: "Asha".into(),
                    },
                    JoinPreviewPerson {
                        id: "person_2".into(),
                        name: "海".into(),
                    },
                ])
            },
            async |environment, port| {
                assert_eq!(environment, JOINER_T3);
                assert_eq!(port, BOARD_LINK_PORTS[0]);
                reverse_for(attempts.clone())
            },
        ),
    )
    .await;
    let preview = preview.unwrap();
    assert_eq!(preview.source_mac_id, SOURCE);
    let people: Vec<_> = preview
        .people
        .iter()
        .map(|person| (person.id.as_str(), person.name.as_str()))
        .collect();
    assert_eq!(people, [("person_1", "Asha"), ("person_2", "海")]);
    assert!(matches!(accepted, Ok(AcceptedBoardLink::PreviewSent)));
    assert_eq!(directory.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
async fn ineligible_preview_reads_no_people_and_exposes_no_response() {
    let directory = tempfile::tempdir().unwrap();
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    let (dialer, listener) = duplex(16);
    let (preview, accepted) = join(
        request_preview(
            SessionVerifiedStream {
                stream: dialer,
                direction: LinkDirection::Dialer,
            },
            JOINER,
            JOINER_T3,
            &attempts,
            SOURCE_T3,
        ),
        SessionVerifiedStream {
            stream: listener,
            direction: LinkDirection::Listener,
        }
        .accept_request_with_reverse(
            directory.path(),
            SOURCE.into(),
            &source_attempts,
            async |peer, environment| {
                assert_eq!(peer, JOINER);
                assert_eq!(environment, JOINER_T3);
                false
            },
            async || panic!("ineligible link requested preview data"),
            async |_, _| -> std::io::Result<SessionVerifiedStream<tokio::io::DuplexStream>> {
                panic!("ineligible link requested a reverse connection")
            },
        ),
    )
    .await;
    assert_eq!(accepted.err().unwrap().kind(), ErrorKind::PermissionDenied);
    assert!(matches!(
        preview.err().unwrap().kind(),
        ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe
    ));
    assert_eq!(directory.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
async fn preview_rejects_an_overlong_people_count_before_reading_records() {
    let attempts = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let (dialer, listener) = duplex(32);
    let (preview, ()) = join(
        request_preview(
            SessionVerifiedStream {
                stream: dialer,
                direction: LinkDirection::Dialer,
            },
            JOINER,
            JOINER_T3,
            &attempts,
            SOURCE_T3,
        ),
        async {
            let mut stream = SessionVerifiedStream {
                stream: listener,
                direction: LinkDirection::Listener,
            };
            let (operation, peer, environment) = stream.read_hello().await.unwrap();
            assert!(operation == PairOperation::Preview);
            assert_eq!(peer, JOINER);
            assert_eq!(environment, JOINER_T3);
            verify_sender(&mut stream, SOURCE_T3, async |_| {
                reverse_for(attempts.clone())
            })
            .await
            .unwrap();
            write_id(&mut stream.stream, SOURCE).await.unwrap();
            stream
                .stream
                .write_u16((MAX_PEOPLE + 1) as u16)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(preview.err().unwrap().kind(), ErrorKind::InvalidData);
}

#[tokio::test]
async fn caller_cannot_get_people_by_claiming_someone_elses_t3_environment() {
    let directory = tempfile::tempdir().unwrap();
    let claimed = Arc::new(JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap());
    let source_attempts = JoinAttempts::new(SOURCE_T3.into(), BOARD_LINK_PORTS[1]).unwrap();
    let (mut outbound, inbound) = duplex(128);

    let (accepted, reply) = join(
        SessionVerifiedStream {
            stream: inbound,
            direction: LinkDirection::Listener,
        }
        .accept_request_with_reverse(
            directory.path(),
            SOURCE.into(),
            &source_attempts,
            async |_, _| true,
            async || panic!("unproven sender requested preview data"),
            async |env, port| {
                assert_eq!(env, JOINER_T3);
                assert_eq!(port, BOARD_LINK_PORTS[0]);
                reverse_for(claimed.clone())
            },
        ),
        async {
            crate::pair_identity::write_hello(
                &mut outbound,
                PairOperation::Preview,
                JOINER,
                JOINER_T3,
            )
            .await
            .unwrap();
            outbound.write_all(&[7; 32]).await.unwrap();
            outbound.write_u16(BOARD_LINK_PORTS[0]).await.unwrap();
            // The claimed Mac has no matching pending join and the actual
            // caller can only guess the nonce.
            outbound.write_all(&[0; 32]).await.unwrap();
            let mut reply = Vec::new();
            outbound.read_to_end(&mut reply).await.unwrap();
            reply
        },
    )
    .await;
    assert_eq!(accepted.err().unwrap().kind(), ErrorKind::PermissionDenied);
    assert_eq!(reply, [JoinRefusal::ReturnLink as u8]);
    assert_eq!(directory.path().read_dir().unwrap().count(), 0);
}
