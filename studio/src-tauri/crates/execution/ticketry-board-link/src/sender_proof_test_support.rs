use std::{io, sync::Arc};

use tokio::io::{duplex, DuplexStream};

use crate::{JoinAttempts, LinkDirection, SessionVerifiedStream};

pub(crate) fn reverse_for(
    attempts: Arc<JoinAttempts>,
) -> io::Result<SessionVerifiedStream<DuplexStream>> {
    let (dialer, listener) = duplex(64);
    tokio::spawn(async move {
        let incoming = SessionVerifiedStream {
            stream: listener,
            direction: LinkDirection::Listener,
        };
        let _ = incoming.accept_join_challenge(&attempts).await;
    });
    Ok(SessionVerifiedStream {
        stream: dialer,
        direction: LinkDirection::Dialer,
    })
}
