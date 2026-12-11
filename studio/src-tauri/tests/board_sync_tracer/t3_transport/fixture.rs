use std::{
    env, fs,
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::Arc,
    time::Duration,
};

use serde_json::Value;
use ticketry_board_link::{AcceptedBoardLink, BoardListener, JoinAttempts, JoinPreviewPerson};
use ticketry_chat_host::{
    AttachedHost, AttachedHostConfig, ChatHostStatus, LinkedPeerTunnelTickets,
};
use tokio::{net::TcpStream, time::timeout};

use super::{BoardBackend, FakeT3Code, LinkedMac};

pub(super) struct Fixture {
    pub(super) source: Server,
    pub(super) destination: Server,
}

pub(super) struct Server {
    port: u16,
    environment: String,
    pairing_code: String,
}

impl Fixture {
    pub(super) fn read() -> Self {
        let path = env::var_os("TICKETRY_T3_BOARD_FIXTURE")
            .expect("TICKETRY_T3_BOARD_FIXTURE must name a private JSON file");
        let metadata = fs::symlink_metadata(&path).expect("inspect private fixture");
        assert!(
            metadata.is_file() && metadata.permissions().mode() & 0o077 == 0,
            "the fixture must be a private regular file"
        );
        let mut json = String::new();
        fs::File::open(path)
            .expect("open private fixture")
            .take(8193)
            .read_to_string(&mut json)
            .expect("read private fixture");
        assert!(json.len() <= 8192, "fixture is too large");
        let value: Value = serde_json::from_str(&json).expect("decode private fixture JSON");
        let source = Server::read(&value["source"]);
        let destination = Server::read(&value["destination"]);
        assert!(source.port != destination.port, "server ports must differ");
        assert!(
            source.environment != destination.environment,
            "server environments must differ"
        );
        Self {
            source,
            destination,
        }
    }
}

impl Fixture {
    /// Use two in-process fake servers that are already linked.
    pub(super) fn of(source: &FakeT3Code, destination: &FakeT3Code) -> Self {
        let server = |fake: &FakeT3Code| Server {
            port: fake.port(),
            environment: fake.environment_id().to_owned(),
            pairing_code: fake.pairing_code(),
        };
        Self {
            source: server(source),
            destination: server(destination),
        }
    }
}

impl Server {
    fn read(value: &Value) -> Self {
        let field = |key: &str| value[key].as_str().expect("missing required server field");
        let port = field("origin")
            .strip_prefix("http://127.0.0.1:")
            .filter(|port| port.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port >= 1024 && !(3773..=3783).contains(port))
            .expect("use a disposable numeric loopback server outside ports 3773–3783");
        Self {
            port,
            environment: field("environmentId").to_owned(),
            pairing_code: field("pairingCode").to_owned(),
        }
    }
}

pub(super) struct Linked {
    pub(super) host: Arc<AttachedHost>,
    pub(super) environment: String,
    pub(super) listener: BoardListener,
    pub(super) attempts: JoinAttempts,
}

impl Linked {
    pub(super) async fn attach(board: &BoardBackend, server: Server) -> io::Result<Self> {
        Self::attach_in(board.data_directory(), server).await
    }

    /// Sign in to `server` with its T3 credential kept in `directory`.
    pub(super) async fn attach_in(directory: &Path, server: Server) -> io::Result<Self> {
        let Server {
            port,
            environment,
            pairing_code,
        } = server;
        let link = format!("http://127.0.0.1:{port}/pair#token={pairing_code}");
        let expected = environment.as_str();
        let signed = ticketry_chat_host::connect(&link, |found| async move {
            if found == expected {
                Ok(())
            } else {
                Err("unexpected disposable environment".to_owned())
            }
        })
        .await
        .map_err(io::Error::other)?;
        signed.save(directory)?;
        let host = AttachedHost::start_for(
            AttachedHostConfig::new(directory.to_owned(), None, 1..=0),
            environment.clone(),
        );
        let mut status = host.subscribe_status();
        timeout(Duration::from_secs(15), async {
            loop {
                match &*status.borrow_and_update() {
                    ChatHostStatus::Ready => return Ok(()),
                    ChatHostStatus::VersionMismatch { .. } | ChatHostStatus::Failed(_) => {
                        return Err(io::Error::other("disposable T3 host refused readiness"));
                    }
                    _ => {}
                }
                status.changed().await.map_err(io::Error::other)?;
            }
        })
        .await
        .map_err(io::Error::other)??;
        let listener = bind_listener(&host).await?;
        let attempts = JoinAttempts::new(environment.clone(), listener.port()?)?;
        Ok(Self {
            host,
            environment,
            listener,
            attempts,
        })
    }

    pub(super) async fn tickets(&self, peer: &str) -> io::Result<LinkedPeerTunnelTickets> {
        self.host
            .pair_linked_peer(peer)
            .await
            .map_err(io::Error::other)?
            .mint_tunnel_tickets()
            .await
            .map_err(io::Error::other)
    }

    pub(super) async fn accept_from(
        &self,
        board: &impl LinkedMac,
        peer: &impl LinkedMac,
        linked_peer: &Linked,
        preview_person: Option<JoinPreviewPerson>,
    ) -> io::Result<AcceptedBoardLink<TcpStream>> {
        self.listener
            .accept()
            .await?
            .admit()
            .await?
            .accept_request(
                board.data_directory(),
                board.mac_id().to_owned(),
                &self.attempts,
                async |mac, environment| {
                    mac == peer.mac_id() && environment == linked_peer.environment
                },
                async || {
                    Ok(vec![
                        preview_person.expect("source preview provides its Person")
                    ])
                },
                async |environment| self.tickets(environment).await,
            )
            .await
    }

    pub(super) async fn answer_reverse_challenge(&self) -> io::Result<()> {
        self.listener
            .accept()
            .await?
            .admit()
            .await?
            .accept_join_challenge(&self.attempts)
            .await
    }
}

/// Another process (a parallel test run or an installed Ticketry with sharing
/// on) may hold some of the fixed Board ports for a while.
async fn bind_listener(host: &Arc<AttachedHost>) -> io::Result<BoardListener> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        match BoardListener::bind(host.clone()).await {
            Err(error)
                if error.kind() == io::ErrorKind::AddrInUse
                    && tokio::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            result => return result,
        }
    }
}
