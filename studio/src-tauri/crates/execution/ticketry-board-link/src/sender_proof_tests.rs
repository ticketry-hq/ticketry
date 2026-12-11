use std::io::ErrorKind;

use futures_util::future::join;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

use super::{accept_challenge, answer_sender_proof};
use crate::{
    pair_identity::write_id, JoinAttempts, LinkDirection, SessionVerifiedStream, BOARD_LINK_PORTS,
};

const JOINER_T3: &str = "joiner-t3";
const SOURCE_T3: &str = "source-t3";

async fn deliver(
    attempts: &JoinAttempts,
    direction: LinkDirection,
    id: &[u8; 32],
    environment: &str,
    nonce: &[u8; 32],
) -> std::io::Result<()> {
    let (mut writer, reader) = duplex(128);
    writer.write_all(id).await.unwrap();
    write_id(&mut writer, environment).await.unwrap();
    writer.write_all(nonce).await.unwrap();
    accept_challenge(
        SessionVerifiedStream {
            stream: reader,
            direction,
        },
        attempts,
    )
    .await
}

#[tokio::test]
async fn only_the_expected_environment_can_deliver_once_to_a_pending_attempt() {
    let attempts = JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap();
    let (mut client, mut server) = duplex(128);
    let (result, ()) = join(
        answer_sender_proof(&mut client, &attempts, SOURCE_T3),
        async {
            let mut id = [0; 32];
            server.read_exact(&mut id).await.unwrap();
            assert_eq!(server.read_u16().await.unwrap(), BOARD_LINK_PORTS[0]);

            let nonce = [7; 32];
            let wrong_route =
                deliver(&attempts, LinkDirection::Listener, &id, "other-t3", &nonce).await;
            assert_eq!(wrong_route.unwrap_err().kind(), ErrorKind::PermissionDenied);
            let wrong_direction =
                deliver(&attempts, LinkDirection::Dialer, &id, SOURCE_T3, &nonce).await;
            assert_eq!(
                wrong_direction.unwrap_err().kind(),
                ErrorKind::PermissionDenied
            );
            deliver(&attempts, LinkDirection::Listener, &id, SOURCE_T3, &nonce)
                .await
                .unwrap();

            let mut returned = [0; 32];
            server.read_exact(&mut returned).await.unwrap();
            assert_eq!(returned, nonce);
            let replay = deliver(&attempts, LinkDirection::Listener, &id, SOURCE_T3, &nonce).await;
            assert_eq!(replay.unwrap_err().kind(), ErrorKind::PermissionDenied);
        },
    )
    .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn closing_the_original_stream_removes_its_pending_attempt() {
    let attempts = JoinAttempts::new(JOINER_T3.into(), BOARD_LINK_PORTS[0]).unwrap();
    let (mut client, mut server) = duplex(128);
    let (result, id) = join(
        answer_sender_proof(&mut client, &attempts, SOURCE_T3),
        async move {
            let mut id = [0; 32];
            server.read_exact(&mut id).await.unwrap();
            server.read_u16().await.unwrap();
            id
        },
    )
    .await;
    assert_eq!(result.unwrap_err().kind(), ErrorKind::UnexpectedEof);
    let stale = deliver(&attempts, LinkDirection::Listener, &id, SOURCE_T3, &[7; 32]).await;
    assert_eq!(stale.unwrap_err().kind(), ErrorKind::PermissionDenied);
}
