use std::{
    io::{self, ErrorKind},
    net::Ipv4Addr,
    sync::Arc,
};

use ticketry_chat_host::AttachedHost;
use tokio::net::{TcpListener, TcpStream};

use crate::SessionVerifiedStream;

/// The loopback port choices a T3 Preview dialler can try on a Board Mac.
pub const BOARD_LINK_PORTS: [u16; 4] = [45191, 45192, 45193, 45194];

/// Owned by the sharing lifecycle. Dropping it closes the listening socket.
/// Callers can receive an admitted stream only through the T3 session check.
pub struct BoardListener {
    socket: TcpListener,
    host: Arc<AttachedHost>,
}

/// A TCP connection waiting for its T3 session check. A listener owner can
/// bound concurrent admissions independently from accepting new sockets.
pub struct PendingBoardAdmission {
    stream: TcpStream,
    host: Arc<AttachedHost>,
}

impl PendingBoardAdmission {
    pub async fn admit(self) -> io::Result<SessionVerifiedStream<TcpStream>> {
        SessionVerifiedStream::admit_listener(self.stream, &self.host).await
    }
}

impl BoardListener {
    /// Start the listener for a Mac with sharing on and a ready My T3 Code host.
    pub async fn bind(host: Arc<AttachedHost>) -> io::Result<Self> {
        if host.endpoint().is_none() {
            return Err(io::Error::new(
                ErrorKind::NotConnected,
                "this Mac's T3 Code connection is unavailable",
            ));
        }
        Ok(Self {
            socket: bind_loopback(&BOARD_LINK_PORTS).await?,
            host,
        })
    }

    pub fn port(&self) -> io::Result<u16> {
        self.socket.local_addr().map(|address| address.port())
    }

    pub async fn accept(&self) -> io::Result<PendingBoardAdmission> {
        let (stream, _) = self.socket.accept().await?;
        Ok(PendingBoardAdmission {
            stream,
            host: self.host.clone(),
        })
    }
}

async fn bind_loopback(ports: &[u16]) -> io::Result<TcpListener> {
    for port in ports {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).await {
            Ok(socket) => return Ok(socket),
            Err(error) if error.kind() == ErrorKind::AddrInUse => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        ErrorKind::AddrInUse,
        "no Board link port is available",
    ))
}

#[cfg(test)]
mod tests {
    use super::bind_loopback;
    use std::net::{IpAddr, Ipv4Addr};

    #[tokio::test]
    async fn chooses_an_available_loopback_port_without_taking_over_an_existing_listener() {
        let occupied = bind_loopback(&[0]).await.unwrap();
        let occupied_address = occupied.local_addr().unwrap();
        let listener = bind_loopback(&[occupied_address.port(), 0]).await.unwrap();
        let address = listener.local_addr().unwrap();
        assert_eq!(address.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_ne!(address.port(), occupied_address.port());
        drop(listener);
        assert!(bind_loopback(&[address.port()]).await.is_ok());
    }
}
