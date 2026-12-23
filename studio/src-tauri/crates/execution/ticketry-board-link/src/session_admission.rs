use std::future::Future;
use std::io::{self, ErrorKind};
use std::time::Duration;

use ticketry_chat_host::AttachedHost;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::{LinkDirection, SessionVerifiedStream};

const MAX_TICKET_BYTES: usize = 8192;
pub(super) const GREETING: [u8; 4] = [0, 255, 84, 51];
pub(super) const ADMISSION_TIMEOUT: Duration = Duration::from_secs(10);

impl<S: AsyncRead + AsyncWrite + Unpin> SessionVerifiedStream<S> {
    /// Check one RPC ticket on this Mac's attached T3 Code before allowing
    /// the link to proceed to pair authentication.
    pub async fn admit_listener(stream: S, host: &AttachedHost) -> io::Result<Self> {
        admit(stream, |ticket| async move {
            host.verify_board_link_ticket(&ticket).await.is_ok()
        })
        .await
    }
}

async fn admit<S, V, F>(stream: S, verify: V) -> io::Result<SessionVerifiedStream<S>>
where
    S: AsyncRead + AsyncWrite + Unpin,
    V: FnOnce(Zeroizing<String>) -> F,
    F: Future<Output = bool>,
{
    admit_within(stream, verify, ADMISSION_TIMEOUT).await
}

async fn admit_within<S, V, F>(
    mut stream: S,
    verify: V,
    limit: Duration,
) -> io::Result<SessionVerifiedStream<S>>
where
    S: AsyncRead + AsyncWrite + Unpin,
    V: FnOnce(Zeroizing<String>) -> F,
    F: Future<Output = bool>,
{
    tokio::time::timeout(limit, async {
        let ticket = read_ticket(&mut stream).await?;
        if !verify(ticket).await {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "T3 Code refused Board link admission",
            ));
        }
        stream.write_all(&GREETING).await?;
        stream.flush().await?;
        Ok(SessionVerifiedStream {
            stream,
            direction: LinkDirection::Listener,
        })
    })
    .await
    .map_err(|_| io::Error::new(ErrorKind::TimedOut, "Board link admission timed out"))?
}

async fn read_ticket(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Zeroizing<String>> {
    // Read only as far as the delimiter so the next protocol frame stays on
    // the same stream, even when both arrive in the same write.
    let mut ticket = Zeroizing::new(String::with_capacity(MAX_TICKET_BYTES));
    loop {
        let byte = stream.read_u8().await?;
        if byte == b'\n' && !ticket.is_empty() {
            return Ok(ticket);
        }
        if ticket.len() == MAX_TICKET_BYTES
            || !(byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'~' | b'-'))
        {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "invalid Board link admission frame",
            ));
        }
        ticket.push(char::from(byte));
    }
}

#[cfg(test)]
#[path = "session_admission_tests.rs"]
mod tests;
