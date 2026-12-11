use std::future::ready;
use std::io::ErrorKind;
use std::time::Duration;

use futures_util::future::{join, FutureExt};
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

use super::{admit, ADMISSION_TIMEOUT, GREETING, MAX_TICKET_BYTES};
use crate::LinkDirection;

#[tokio::test]
async fn verification_precedes_greeting_and_preserves_following_bytes() {
    let (mut dialer, listener) = duplex(64);
    let (release, await_release) = oneshot::channel();
    let (entered, await_entered) = oneshot::channel();

    let (admitted, ()) = join(
        admit(listener, |ticket| async move {
            assert!(ticket.as_str() == "abc.DEF_012-~");
            entered.send(()).unwrap();
            await_release.await.unwrap();
            true
        }),
        async {
            dialer
                .write_all(b"abc.DEF_012-~\nnext frame")
                .await
                .unwrap();
            await_entered.await.unwrap();
            assert!(dialer.read_u8().now_or_never().is_none());
            release.send(()).unwrap();
            let mut greeting = [0; GREETING.len()];
            dialer.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting, GREETING);
        },
    )
    .await;

    let mut admitted = admitted.unwrap();
    assert!(matches!(admitted.direction, LinkDirection::Listener));
    let mut bytes = [0; 10];
    admitted.stream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"next frame");
}

#[tokio::test]
async fn invalid_or_overlong_line_is_refused_without_verification() {
    let mut overlong = vec![b'a'; MAX_TICKET_BYTES + 1];
    overlong.push(b'\n');
    for line in [&b"\n"[..], b"abc?\n", b"abc\r\n", b"abc\xFF\n", &overlong] {
        let (mut dialer, listener) = duplex(MAX_TICKET_BYTES + 2);
        dialer.write_all(line).await.unwrap();
        let error = admit(listener, |_| -> std::future::Ready<bool> {
            panic!("malformed ticket reached verification")
        })
        .await
        .err()
        .unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert_eq!(
            dialer.read_u8().await.unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
    }
}

#[tokio::test]
async fn maximum_size_ticket_can_reach_verification_but_refusal_sends_no_greeting() {
    let mut line = vec![b'a'; MAX_TICKET_BYTES];
    line.extend_from_slice(b"\npremature bytes");
    let (mut dialer, listener) = duplex(line.len());
    dialer.write_all(&line).await.unwrap();

    let error = admit(listener, |ticket| {
        assert_eq!(ticket.len(), MAX_TICKET_BYTES);
        ready(false)
    })
    .await
    .err()
    .unwrap();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert_eq!(
        dialer.read_u8().await.unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[tokio::test]
async fn stalled_ticket_or_session_check_expires() {
    tokio::time::pause();
    for line in [&b"partial"[..], b"complete\n"] {
        let (mut dialer, listener) = duplex(64);
        dialer.write_all(line).await.unwrap();
        let started = tokio::time::Instant::now();
        let error = admit(listener, |_| std::future::pending())
            .await
            .err()
            .unwrap();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        assert!(
            (ADMISSION_TIMEOUT..=ADMISSION_TIMEOUT + Duration::from_millis(2))
                .contains(&started.elapsed())
        );
        assert_eq!(
            dialer.read_u8().await.unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
    }
}
