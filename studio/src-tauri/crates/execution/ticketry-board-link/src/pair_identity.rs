use std::{
    io::{self, ErrorKind},
    path::Path,
};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    session_admission::ADMISSION_TIMEOUT, AuthenticatedBoardLink, EstablishedPair, LinkDirection,
    SessionVerifiedStream,
};

pub(super) const MAX_ID_BYTES: usize = 128;

impl<S: AsyncRead + AsyncWrite + Unpin> SessionVerifiedStream<S> {
    /// Pick an enrolled key on an admitted listener stream and prove its
    /// Board Mac identity. The incoming names can only select a saved key.
    pub async fn accept_enrolled(
        mut self,
        data_dir: &Path,
        local_mac_id: String,
    ) -> io::Result<AuthenticatedBoardLink<S>> {
        let (operation, peer, environment) = self.read_hello().await?;
        if operation != PairOperation::Sync {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "Board pair enrollment requires approval",
            ));
        }
        self.prove_enrolled(data_dir, local_mac_id, peer, environment, operation)
            .await
    }

    pub(super) async fn read_hello(&mut self) -> io::Result<(PairOperation, String, String)> {
        tokio::time::timeout(ADMISSION_TIMEOUT, async {
            let operation = self.read_operation().await?;
            let (peer, environment) = self.read_claim().await?;
            Ok((operation, peer, environment))
        })
        .await
        .map_err(|_| identity_timeout())?
    }

    pub(super) async fn read_operation(&mut self) -> io::Result<PairOperation> {
        if !matches!(self.direction, LinkDirection::Listener) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a Board listener stream",
            ));
        }
        match self.stream.read_u8().await? {
            1 => Ok(PairOperation::Sync),
            2 => Ok(PairOperation::Enroll),
            3 => Ok(PairOperation::Preview),
            4 => Ok(PairOperation::OriginChallenge),
            5 => Ok(PairOperation::Commands),
            7 => Ok(PairOperation::Introduce),
            _ => Err(io::Error::new(
                ErrorKind::InvalidData,
                "unknown Board link operation",
            )),
        }
    }

    pub(super) async fn read_claim(&mut self) -> io::Result<(String, String)> {
        let peer = read_id(&mut self.stream).await?;
        let environment = read_id(&mut self.stream).await?;
        Ok((peer, environment))
    }

    pub(super) async fn prove_enrolled(
        self,
        data_dir: &Path,
        local_mac_id: String,
        peer: String,
        environment: String,
        operation: PairOperation,
    ) -> io::Result<AuthenticatedBoardLink<S>> {
        let pair = EstablishedPair::load(data_dir, local_mac_id, peer, &environment)?.ok_or_else(
            || io::Error::new(ErrorKind::PermissionDenied, "Board pair is not enrolled"),
        )?;
        pair.authenticate_operation(self, operation).await
    }
}

impl EstablishedPair {
    pub(super) async fn admit_dialer<S>(
        &self,
        stream: S,
        local_environment_id: &str,
    ) -> io::Result<AuthenticatedBoardLink<S>>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.admit_dialer_for(stream, local_environment_id, PairOperation::Sync)
            .await
    }

    pub(super) async fn admit_dialer_for<S>(
        &self,
        mut stream: S,
        local_environment_id: &str,
        operation: PairOperation,
    ) -> io::Result<AuthenticatedBoardLink<S>>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        tokio::time::timeout(ADMISSION_TIMEOUT, async {
            write_hello(
                &mut stream,
                operation,
                &self.local_mac_id,
                local_environment_id,
            )
            .await?;
            stream.flush().await
        })
        .await
        .map_err(|_| identity_timeout())??;
        self.authenticate_operation(
            SessionVerifiedStream {
                stream,
                direction: LinkDirection::Dialer,
            },
            operation,
        )
        .await
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum PairOperation {
    Sync = 1,
    Enroll = 2,
    Preview = 3,
    OriginChallenge = 4,
    Commands = 5,
    // Opcode 6 used the dialing Mac as the key owner.
    Introduce = 7,
}

pub(super) async fn write_hello(
    stream: &mut (impl AsyncWrite + Unpin),
    operation: PairOperation,
    local_mac_id: &str,
    local_environment_id: &str,
) -> io::Result<()> {
    stream.write_u8(operation as u8).await?;
    write_id(stream, local_mac_id).await?;
    write_id(stream, local_environment_id).await
}

pub(super) async fn write_id(stream: &mut (impl AsyncWrite + Unpin), id: &str) -> io::Result<()> {
    if !valid_id(id.as_bytes()) {
        return Err(invalid_identity());
    }
    stream.write_u8(id.len() as u8).await?;
    stream.write_all(id.as_bytes()).await
}

pub(super) async fn read_id(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let length = usize::from(stream.read_u8().await?);
    if !(1..=MAX_ID_BYTES).contains(&length) {
        return Err(invalid_identity());
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await?;
    if !valid_id(&bytes) {
        return Err(invalid_identity());
    }
    String::from_utf8(bytes).map_err(|_| invalid_identity())
}

pub(super) fn valid_id(bytes: &[u8]) -> bool {
    (1..=MAX_ID_BYTES).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(super) fn identity_timeout() -> io::Error {
    io::Error::new(ErrorKind::TimedOut, "Board pair identification timed out")
}

fn invalid_identity() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid Board pair identity")
}

#[cfg(test)]
mod tests {
    use futures_util::future::join;
    use tokio::io::duplex;

    use crate::{EstablishedPair, LinkDirection, SessionVerifiedStream};

    #[tokio::test]
    async fn a_link_can_select_only_the_pair_bound_to_its_board_mac_and_t3_environment() {
        let directory = tempfile::tempdir().unwrap();
        let dialer =
            EstablishedPair::new("dialer".into(), "listener".into(), [7; 32].into()).unwrap();
        let listener =
            EstablishedPair::new("listener".into(), "dialer".into(), [7; 32].into()).unwrap();
        listener.store(directory.path(), "dialer-t3").unwrap();

        for environment in ["different-t3", "dialer-t3"] {
            let (outbound, inbound) = duplex(64);
            let incoming = SessionVerifiedStream {
                stream: inbound,
                direction: LinkDirection::Listener,
            };
            let (dialed, accepted) = join(
                dialer.admit_dialer(outbound, environment),
                incoming.accept_enrolled(directory.path(), "listener".into()),
            )
            .await;
            if environment == "dialer-t3" {
                assert_eq!(dialed.unwrap().into_parts().0, "listener");
                assert_eq!(accepted.unwrap().into_parts().0, "dialer");
            } else {
                assert!(dialed.is_err());
                assert!(accepted.is_err());
            }
        }
    }
}
