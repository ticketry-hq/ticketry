//! The fake T3 Code's two WebSocket routes: the orchestration RPC socket and
//! the Preview tunnel, which relays binary frames to a loopback TCP port.

use std::{
    collections::HashMap,
    sync::{atomic::Ordering, Arc},
};

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::FakeState;

type Params = Query<HashMap<String, String>>;

pub(super) fn routes() -> Router<Arc<FakeState>> {
    Router::new()
        .route("/ws", get(rpc_socket))
        .route("/api/preview/tunnel", get(preview_tunnel))
}

async fn rpc_socket(
    State(state): State<Arc<FakeState>>,
    Query(query): Params,
    upgrade: WebSocketUpgrade,
) -> Response {
    let ticket = query
        .get("wsTicket")
        .map(String::as_str)
        .unwrap_or_default();
    if !state.redeem_rpc_ticket(ticket) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    upgrade.on_upgrade(move |socket| serve_rpc(socket, state))
}

async fn serve_rpc(mut socket: WebSocket, state: Arc<FakeState>) {
    while let Some(Ok(message)) = socket.recv().await {
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if frame["_tag"] != "Request" {
            continue;
        }
        let value = state.peer_reply(frame["tag"].as_str().unwrap_or_default(), &frame["payload"]);
        let reply = json!({ "_tag": "Exit", "requestId": frame["id"],
                            "exit": { "_tag": "Success", "value": value } });
        if socket
            .send(Message::Text(reply.to_string().into()))
            .await
            .is_err()
        {
            break;
        }
    }
}

async fn preview_tunnel(
    State(state): State<Arc<FakeState>>,
    Query(query): Params,
    upgrade: WebSocketUpgrade,
) -> Response {
    let media = query
        .get("wsTicket")
        .map(String::as_str)
        .unwrap_or_default();
    if !state.redeem_media_ticket(media) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(port) = query.get("port").and_then(|port| port.parse::<u16>().ok()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let target = if state
        .preview_port
        .get()
        .is_none_or(|allowed| *allowed == port)
    {
        TcpStream::connect(("127.0.0.1", port)).await.ok()
    } else {
        None
    };
    let Some(target) = target else {
        return (StatusCode::BAD_GATEWAY, [("x-t3-tunnel-port-refused", "1")]).into_response();
    };
    state.tunnels.fetch_add(1, Ordering::SeqCst);
    upgrade.on_upgrade(move |socket| relay(socket, target))
}

/// Carry bytes both ways until either end closes, as T3's Preview does.
async fn relay(socket: WebSocket, target: TcpStream) {
    let (mut sink, mut source) = socket.split();
    let (mut reader, mut writer) = target.into_split();
    let inbound = async {
        while let Some(Ok(message)) = source.next().await {
            match message {
                Message::Binary(bytes) => {
                    if writer.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        let _ = writer.shutdown().await;
    };
    let outbound = async {
        let mut buffer = vec![0; 64 * 1024];
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let frame = Message::Binary(buffer[..read].to_vec().into());
                    if sink.send(frame).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = sink.close().await;
    };
    futures_util::future::join(inbound, outbound).await;
}
