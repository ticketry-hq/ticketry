use std::io::ErrorKind;

use futures_util::{future::join, SinkExt};
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio_tungstenite::{
    tungstenite::{protocol::Role, Message},
    WebSocketStream,
};

use super::{PreviewStream, WRITE_CHUNK};

async fn sockets() -> (WebSocketStream<DuplexStream>, WebSocketStream<DuplexStream>) {
    let (left, right) = duplex(1024);
    join(
        WebSocketStream::from_raw_socket(left, Role::Client, None),
        WebSocketStream::from_raw_socket(right, Role::Server, None),
    )
    .await
}

#[tokio::test]
async fn read_and_write_preserve_bytes_across_message_and_buffer_boundaries() {
    let (a, b) = sockets().await;
    let payload = vec![0xa5; 2 * WRITE_CHUNK + 17];
    let mut left = PreviewStream::new(a);
    let mut right = PreviewStream::new(b);
    let ((), ()) = join(
        async {
            left.write_all(&payload).await.unwrap();
            left.flush().await.unwrap();
            let mut response = [0; 3];
            left.read_exact(&mut response).await.unwrap();
            assert_eq!(&response, &[0, 255, 42]);
        },
        async {
            let mut received = vec![0; payload.len()];
            for part in received.chunks_mut(3031) {
                right.read_exact(part).await.unwrap();
            }
            assert_eq!(received, payload);
            right.write_all(&[0, 255, 42]).await.unwrap();
            right.flush().await.unwrap();
        },
    )
    .await;
}

#[tokio::test]
async fn a_text_message_cannot_be_consumed_as_board_bytes() {
    let (mut a, b) = sockets().await;
    let mut receiver = PreviewStream::new(b);
    a.send(Message::Text("text".into())).await.unwrap();
    assert_eq!(
        receiver.read_u8().await.unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}
