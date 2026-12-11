//! Adapt T3 Preview's binary WebSocket messages to the Board's byte stream.

use std::{
    io::{self, ErrorKind},
    pin::Pin,
    task::{Context, Poll},
};

use futures_util::{Sink, Stream};
use ticketry_chat_host::{LinkedPeerError, LinkedPeerTunnelTickets};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio_tungstenite::{
    tungstenite::{Bytes, Message},
    WebSocketStream,
};

use crate::{
    session_admission::{ADMISSION_TIMEOUT, GREETING},
    AuthenticatedBoardLink, EstablishedPair,
};

const WRITE_CHUNK: usize = 64 * 1024;

pub(super) struct PreviewStream<S> {
    socket: WebSocketStream<S>,
    incoming: Bytes,
}

impl<S> PreviewStream<S> {
    pub(super) fn new(socket: WebSocketStream<S>) -> Self {
        Self {
            socket,
            incoming: Bytes::new(),
        }
    }
}

impl EstablishedPair {
    /// Open a Preview tunnel to the verified linked T3 server. The listener
    /// acknowledges its T3 session check before either Board Mac proves the
    /// pair key over the same connection.
    pub async fn dial_preview(
        &self,
        tickets: LinkedPeerTunnelTickets,
        port: u16,
        local_environment_id: &str,
    ) -> io::Result<AuthenticatedBoardLink<impl AsyncRead + AsyncWrite + Unpin>> {
        let stream = dial_admitted(tickets, port).await?;
        self.admit_dialer(stream.stream, local_environment_id).await
    }
}

pub(super) async fn dial_admitted(
    tickets: LinkedPeerTunnelTickets,
    port: u16,
) -> io::Result<crate::SessionVerifiedStream<impl AsyncRead + AsyncWrite + Unpin>> {
    if !crate::BOARD_LINK_PORTS.contains(&port) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "port is outside the Board listener range",
        ));
    }
    let socket = tickets.open(port).await.map_err(|error| {
        let kind = match error {
            LinkedPeerError::PreviewDisabled => ErrorKind::PermissionDenied,
            LinkedPeerError::NoBoardListener => ErrorKind::ConnectionRefused,
            _ => ErrorKind::Other,
        };
        io::Error::new(kind, error)
    })?;
    let mut stream = PreviewStream::new(socket);
    let mut greeting = [0; GREETING.len()];
    tokio::time::timeout(ADMISSION_TIMEOUT, stream.read_exact(&mut greeting))
        .await
        .map_err(|_| io::Error::new(ErrorKind::TimedOut, "Board listener did not answer"))??;
    if greeting != GREETING {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Board listener did not confirm T3 session admission",
        ));
    }
    Ok(crate::SessionVerifiedStream {
        stream,
        direction: crate::LinkDirection::Dialer,
    })
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for PreviewStream<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        output: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if output.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        for _ in 0..16 {
            if !this.incoming.is_empty() {
                let bytes = this
                    .incoming
                    .split_to(output.remaining().min(this.incoming.len()));
                output.put_slice(&bytes);
                return Poll::Ready(Ok(()));
            }
            let message = match Pin::new(&mut this.socket).poll_next(cx) {
                Poll::Ready(message) => message,
                Poll::Pending => return Poll::Pending,
            };
            match message {
                Some(Ok(Message::Binary(bytes))) => this.incoming = bytes,
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_))) | None => return Poll::Ready(Ok(())),
                Some(Ok(_)) => {
                    return Poll::Ready(Err(io::Error::new(
                        ErrorKind::InvalidData,
                        "Board Preview tunnel returned a non-binary message",
                    )))
                }
                Some(Err(_)) => return Poll::Ready(Err(closed())),
            }
        }
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for PreviewStream<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        input: &[u8],
    ) -> Poll<io::Result<usize>> {
        if input.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let mut socket = Pin::new(&mut self.get_mut().socket);
        match socket.as_mut().poll_ready(cx) {
            Poll::Ready(result) => result.map_err(|_| closed())?,
            Poll::Pending => return Poll::Pending,
        }
        let length = input.len().min(WRITE_CHUNK);
        socket
            .start_send(Message::Binary(Bytes::copy_from_slice(&input[..length])))
            .map_err(|_| closed())?;
        Poll::Ready(Ok(length))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().socket)
            .poll_flush(cx)
            .map_err(|_| closed())
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().socket)
            .poll_close(cx)
            .map_err(|_| closed())
    }
}

fn closed() -> io::Error {
    io::Error::new(ErrorKind::ConnectionAborted, "Board Preview tunnel closed")
}

#[cfg(test)]
#[path = "preview_stream_tests.rs"]
mod tests;
