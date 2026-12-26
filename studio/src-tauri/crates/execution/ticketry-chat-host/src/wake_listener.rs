//! Stands on the sidecar's port while it rests, so whoever connects — a chat
//! view, a phone, a call from this process — wakes it instead of being refused.
//!
//! The connections that arrive are held, not answered. Once the sidecar
//! listens again each is joined to it byte for byte, so the caller sees one
//! slow answer and nothing else. The listener is closed before the sidecar is
//! started: both may not listen on one port, but a connection already accepted
//! does not stop the sidecar binding it.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::time::Instant;

/// A stopping sidecar releases its port within milliseconds.
const REBIND_EVERY: Duration = Duration::from_millis(2);
const BACKLOG: u32 = 128;

pub(crate) struct WakeListener {
    listener: TcpListener,
    address: SocketAddr,
}

/// The connections that woke the sidecar.
#[derive(Default)]
pub(crate) struct HeldConnections(Vec<TcpStream>);

impl WakeListener {
    /// Listens on `port` as soon as its current owner lets go, for at most
    /// `limit`.
    pub(crate) async fn take_over(port: u16, limit: Duration) -> io::Result<Self> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let deadline = Instant::now() + limit;
        loop {
            match listen(address) {
                Ok(listener) => return Ok(Self { listener, address }),
                Err(error) if Instant::now() >= deadline => return Err(error),
                Err(_) => tokio::time::sleep(REBIND_EVERY).await,
            }
        }
    }

    /// Waits for a connection. Cancel-safe: none is lost when it is dropped.
    pub(crate) async fn first(&self) -> io::Result<HeldConnections> {
        let (stream, _) = self.listener.accept().await?;
        Ok(HeldConnections(vec![stream]))
    }

    /// Stops listening, keeping every connection that already arrived.
    pub(crate) fn close(self, held: &mut HeldConnections) {
        let Ok(listener) = self.listener.into_std() else {
            return;
        };
        while let Ok((stream, _)) = listener.accept() {
            if stream.set_nonblocking(true).is_ok() {
                held.0.extend(TcpStream::from_std(stream));
            }
        }
    }

    pub(crate) fn address(&self) -> SocketAddr {
        self.address
    }
}

fn listen(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = TcpSocket::new_v4()?;
    // Connections of the stopped sidecar may linger on the port.
    socket.set_reuseaddr(true)?;
    socket.bind(address)?;
    socket.listen(BACKLOG)
}

impl HeldConnections {
    /// Joins each held connection to the server now listening on `address`.
    pub(crate) fn join_to(self, address: SocketAddr) {
        for mut caller in self.0 {
            tokio::spawn(async move {
                if let Ok(mut server) = TcpStream::connect(address).await {
                    let _ = tokio::io::copy_bidirectional(&mut caller, &mut server).await;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    const LIMIT: Duration = Duration::from_secs(5);

    async fn free_port() -> u16 {
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        probe.local_addr().unwrap().port()
    }

    #[tokio::test]
    async fn callers_that_arrive_while_resting_reach_the_server_that_follows() {
        let port = free_port().await;
        let listener = WakeListener::take_over(port, LIMIT).await.unwrap();
        let address = listener.address();
        let mut callers = Vec::new();
        for name in ["one", "two"] {
            let mut caller = TcpStream::connect(address).await.unwrap();
            caller.write_all(name.as_bytes()).await.unwrap();
            callers.push(caller);
        }
        let mut held = listener.first().await.unwrap();
        listener.close(&mut held);
        assert_eq!(held.0.len(), 2);

        // The sidecar binds the port while the held connections live.
        let server = listen(address).unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = server.accept().await {
                tokio::spawn(async move {
                    let mut heard = [0; 3];
                    stream.read_exact(&mut heard).await.unwrap();
                    heard.make_ascii_uppercase();
                    stream.write_all(&heard).await.unwrap();
                });
            }
        });
        held.join_to(address);
        for (caller, wanted) in callers.iter_mut().zip(["ONE", "TWO"]) {
            let mut answer = String::new();
            let read = caller.read_to_string(&mut answer);
            tokio::time::timeout(LIMIT, read).await.unwrap().unwrap();
            assert_eq!(answer, wanted);
        }
    }

    #[tokio::test]
    async fn the_port_is_taken_as_soon_as_its_owner_lets_go_and_not_before() {
        let owner = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = owner.local_addr().unwrap().port();
        assert!(WakeListener::take_over(port, Duration::from_millis(20))
            .await
            .is_err());
        let taking = tokio::spawn(WakeListener::take_over(port, LIMIT));
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(owner);
        assert!(taking.await.unwrap().is_ok());
    }
}
