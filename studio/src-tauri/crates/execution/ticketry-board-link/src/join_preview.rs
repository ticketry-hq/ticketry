use std::io::{self, ErrorKind};

use ticketry_chat_host::LinkedPeerTunnelTickets;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    pair_identity::{read_id, valid_id, write_hello, write_id, PairOperation},
    preview_stream::dial_admitted,
    sender_proof::{answer_sender_proof, PROOF_TIMEOUT},
    JoinAttempts, SessionVerifiedStream,
};

const MAX_PEOPLE: usize = 256;
const MAX_NAME_BYTES: usize = 1024;

/// The existing Person identity and name shown when joining.
pub struct JoinPreviewPerson {
    pub id: String,
    pub name: String,
}

/// The source Board Mac and the identity choices it can offer to a joining Mac.
pub struct JoinPreview {
    pub source_mac_id: String,
    pub people: Vec<JoinPreviewPerson>,
}

impl JoinPreview {
    /// Read a one-shot preview from the selected, verified T3 environment.
    pub async fn request(
        joining_mac_id: &str,
        local_environment_id: &str,
        expected_peer_environment: &str,
        tickets: LinkedPeerTunnelTickets,
        port: u16,
        attempts: &JoinAttempts,
    ) -> io::Result<Self> {
        if tickets.environment_id() != expected_peer_environment {
            return Err(refused());
        }
        attempts.require_local_environment(local_environment_id)?;
        let stream = dial_admitted(tickets, port).await?;
        request_preview(
            stream,
            joining_mac_id,
            local_environment_id,
            attempts,
            expected_peer_environment,
        )
        .await
    }
}

async fn request_preview<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: SessionVerifiedStream<S>,
    joining_mac_id: &str,
    local_environment_id: &str,
    attempts: &JoinAttempts,
    expected_peer_environment: &str,
) -> io::Result<JoinPreview> {
    tokio::time::timeout(PROOF_TIMEOUT, async {
        write_hello(
            &mut stream.stream,
            PairOperation::Preview,
            joining_mac_id,
            local_environment_id,
        )
        .await?;
        answer_sender_proof(&mut stream.stream, attempts, expected_peer_environment).await?;
        let source_mac_id = read_id(&mut stream.stream).await?;
        if source_mac_id == joining_mac_id {
            return Err(refused());
        }
        let count = usize::from(stream.stream.read_u16().await?);
        if count > MAX_PEOPLE {
            return Err(invalid_preview());
        }
        let mut people = Vec::with_capacity(count);
        for _ in 0..count {
            let id = read_id(&mut stream.stream).await?;
            let length = usize::from(stream.stream.read_u16().await?);
            if !(1..=MAX_NAME_BYTES).contains(&length) {
                return Err(invalid_preview());
            }
            let mut bytes = vec![0; length];
            stream.stream.read_exact(&mut bytes).await?;
            let name = String::from_utf8(bytes).map_err(|_| invalid_preview())?;
            people.push(JoinPreviewPerson { id, name });
        }
        Ok(JoinPreview {
            source_mac_id,
            people,
        })
    })
    .await
    .map_err(|_| preview_timeout())?
}

pub(super) async fn send_preview(
    stream: &mut (impl AsyncWrite + Unpin),
    source_mac_id: &str,
    people: Vec<JoinPreviewPerson>,
) -> io::Result<()> {
    if !valid_id(source_mac_id.as_bytes())
        || people.len() > MAX_PEOPLE
        || people.iter().any(|person| {
            !valid_id(person.id.as_bytes()) || !(1..=MAX_NAME_BYTES).contains(&person.name.len())
        })
    {
        return Err(invalid_preview());
    }
    write_id(stream, source_mac_id).await?;
    stream.write_u16(people.len() as u16).await?;
    for person in people {
        write_id(stream, &person.id).await?;
        stream.write_u16(person.name.len() as u16).await?;
        stream.write_all(person.name.as_bytes()).await?;
    }
    stream.flush().await?;
    stream.shutdown().await
}

fn invalid_preview() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid Board join preview")
}

fn refused() -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, "Board join preview refused")
}

fn preview_timeout() -> io::Error {
    io::Error::new(ErrorKind::TimedOut, "Board join preview timed out")
}

#[cfg(test)]
#[path = "join_preview_tests.rs"]
mod tests;
