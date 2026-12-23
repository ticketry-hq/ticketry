//! One versioned request and response over an admitted, proven Board pair.

use std::{
    io::{self, Cursor, ErrorKind},
    time::Duration,
};

use serde::{de::DeserializeOwned, Serialize};
use ticketry_chat_host::LinkedPeerTunnelTickets;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::timeout,
};

use crate::{
    pair_identity::PairOperation, preview_stream::dial_admitted, AuthenticatedBoardLink,
    EstablishedPair,
};

const WIRE_VERSION: u8 = 1;
const REQUEST: u8 = 1;
const RESPONSE: u8 = 2;
const MAX_FRAME_BYTES: usize = 16 * 1024;
const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(90);

/// A single command exchange on a dedicated, authenticated Board connection.
pub struct BoardCommandConnection<S>(pub(super) AuthenticatedBoardLink<S>);

impl<S> BoardCommandConnection<S> {
    pub fn peer_mac_id(&self) -> &str {
        &self.0.peer_mac_id
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> BoardCommandConnection<S> {
    /// Send one application request and return one decoded response.
    pub async fn request<Req: Serialize, Res: DeserializeOwned>(
        self,
        request: &Req,
    ) -> io::Result<Res> {
        self.request_within(request, RESPONSE_TIMEOUT).await
    }

    async fn request_within<Req: Serialize, Res: DeserializeOwned>(
        self,
        request: &Req,
        response_limit: Duration,
    ) -> io::Result<Res> {
        let (_, mut stream) = self.0.into_parts();
        timeout(FRAME_TIMEOUT, write_frame(&mut stream, REQUEST, request))
            .await
            .map_err(|_| timed_out())??;
        timeout(response_limit, read_frame(&mut stream, RESPONSE))
            .await
            .map_err(|_| timed_out())?
    }

    /// Decode one request and give the Board owner the proven source Mac.
    /// The application checks current membership and returns its typed outcome.
    pub async fn serve<Req: DeserializeOwned, Res: Serialize>(
        self,
        handler: impl AsyncFnOnce(&str, Req) -> io::Result<Res>,
    ) -> io::Result<()> {
        let (peer_mac_id, mut stream) = self.0.into_parts();
        let request = timeout(FRAME_TIMEOUT, read_frame(&mut stream, REQUEST))
            .await
            .map_err(|_| timed_out())??;
        let response = timeout(RESPONSE_TIMEOUT, handler(&peer_mac_id, request))
            .await
            .map_err(|_| timed_out())??;
        timeout(FRAME_TIMEOUT, write_frame(&mut stream, RESPONSE, &response))
            .await
            .map_err(|_| timed_out())?
    }
}

impl EstablishedPair {
    /// Open a separate Preview connection and prove the enrolled pair for
    /// the command operation before exchanging any command payload.
    pub async fn dial_command_preview(
        &self,
        tickets: LinkedPeerTunnelTickets,
        port: u16,
        local_environment_id: &str,
    ) -> io::Result<BoardCommandConnection<impl AsyncRead + AsyncWrite + Unpin>> {
        let stream = dial_admitted(tickets, port).await?;
        self.admit_dialer_for(stream.stream, local_environment_id, PairOperation::Commands)
            .await
            .map(BoardCommandConnection)
    }
}

async fn read_frame<T: DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
    frame_kind: u8,
) -> io::Result<T> {
    if stream.read_u8().await? != WIRE_VERSION || stream.read_u8().await? != frame_kind {
        return Err(invalid_frame());
    }
    let length = usize::from(stream.read_u16().await?);
    if !(1..=MAX_FRAME_BYTES).contains(&length) {
        return Err(invalid_frame());
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await?;
    serde_json::from_slice(&body).map_err(|_| invalid_frame())
}

async fn write_frame<T: Serialize>(
    stream: &mut (impl AsyncWrite + Unpin),
    frame_kind: u8,
    value: &T,
) -> io::Result<()> {
    let mut bytes = [0; MAX_FRAME_BYTES];
    let mut body = Cursor::new(bytes.as_mut_slice());
    serde_json::to_writer(&mut body, value)
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "invalid Board command payload"))?;
    let length = body.position() as u16;
    stream.write_all(&[WIRE_VERSION, frame_kind]).await?;
    stream.write_u16(length).await?;
    stream.write_all(&bytes[..usize::from(length)]).await?;
    stream.flush().await
}

fn invalid_frame() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid Board command frame")
}

fn timed_out() -> io::Error {
    io::Error::new(ErrorKind::TimedOut, "Board command exchange timed out")
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
