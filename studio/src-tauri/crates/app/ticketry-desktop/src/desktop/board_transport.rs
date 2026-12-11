//! Compose the selected local T3 Code with the authenticated Board protocol.

use std::{io, path::Path, sync::Arc};

use sea_orm::{DatabaseConnection, EntityTrait, QuerySelect};
use ticketry_board_link::{
    AcceptedBoardLink, AuthenticatedBoardJoin, AuthenticatedBoardLink, BOARD_LINK_PORTS,
    BoardCommandConnection, BoardListener, BoardPeerIntroduction, EstablishedPair, JoinAttempts,
    JoinPreview, JoinPreviewPerson, SessionVerifiedStream,
};
use ticketry_chat_host::{AttachedHost, LinkedPeerTunnelTickets};
use ticketry_entities::{BoardMacEntity, PersonEntity};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};

use super::board_introductions;

pub(super) trait BoardIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> BoardIo for T {}

pub(super) struct BoardTransport {
    host: Arc<AttachedHost>,
    environment: String,
    pub(super) listener: BoardListener,
    attempts: Arc<JoinAttempts>,
}

impl BoardTransport {
    /// The caller owns the listener for active sharing or for a user-requested join.
    pub(super) async fn bind(host: Arc<AttachedHost>, environment: String) -> io::Result<Self> {
        let listener = BoardListener::bind(host.clone()).await?;
        let attempts = Arc::new(JoinAttempts::new(environment.clone(), listener.port()?)?);
        Ok(Self {
            host,
            environment,
            listener,
            attempts,
        })
    }

    /// A joining Mac receives only challenges while the requester is active.
    /// Cancellation drops the listener and any admitted socket in this future.
    pub(super) async fn while_joining<T>(
        &self,
        request: impl std::future::Future<Output = io::Result<T>>,
    ) -> io::Result<T> {
        let challenges = async {
            let mut admissions = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    pending = self.listener.accept(), if admissions.len() < 8 => {
                        let pending = pending?;
                        let attempts = self.attempts.clone();
                        admissions.spawn(async move {
                            if let Ok(stream) = pending.admit().await {
                                let _ = stream.accept_join_challenge(&attempts).await;
                            }
                        });
                    }
                    _ = admissions.join_next(), if !admissions.is_empty() => {},
                }
            }
        };
        tokio::select! {
            outcome = request => outcome,
            stopped = challenges => stopped,
        }
    }

    pub(super) async fn accept(
        &self,
        stream: SessionVerifiedStream<TcpStream>,
        database: &DatabaseConnection,
        data_directory: &Path,
        local_mac: &str,
    ) -> io::Result<AcceptedBoardLink<TcpStream>> {
        let sharing = is_sharing(database, local_mac).await?;
        let admitted = stream
            .accept_request_with_introductions(
                data_directory,
                local_mac.to_owned(),
                &self.attempts,
                async |peer, _| {
                    sharing
                        && !ticketry_settings::has_departed(database, peer)
                            .await
                            .unwrap_or(true)
                },
                async || preview_people(database).await,
                async |peer| self.tickets(peer).await,
                async |introduction| {
                    self.allow_introduction(database, local_mac, introduction)
                        .await
                        .unwrap_or(false)
                },
            )
            .await?;
        if let AcceptedBoardLink::Enrolled(link) = &admitted {
            if !is_sharing(database, local_mac).await?
                || ticketry_settings::has_departed(database, link.peer_mac_id())
                    .await
                    .map_err(io::Error::other)?
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Board sync requires active membership",
                ));
            }
        }
        if matches!(&admitted, AcceptedBoardLink::Commands(_))
            && !is_sharing(database, local_mac).await?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Board sharing is off",
            ));
        }
        Ok(admitted)
    }

    pub(super) async fn preview(
        &self,
        local_mac: &str,
        peer_environment: &str,
    ) -> io::Result<JoinPreview> {
        dial(&self.host, peer_environment, |tickets, port| {
            JoinPreview::request(
                local_mac,
                &self.environment,
                peer_environment,
                tickets,
                port,
                &self.attempts,
            )
        })
        .await
    }

    pub(super) async fn enroll(
        &self,
        data_directory: &Path,
        local_mac: &str,
        source_mac: &str,
        peer_environment: &str,
    ) -> io::Result<AuthenticatedBoardJoin<impl AsyncRead + AsyncWrite + Unpin>> {
        dial(&self.host, peer_environment, |tickets, port| {
            EstablishedPair::enroll_preview(
                data_directory,
                local_mac.to_owned(),
                source_mac.to_owned(),
                &self.environment,
                peer_environment,
                tickets,
                port,
                &self.attempts,
            )
        })
        .await
    }

    pub(super) async fn reconnect(
        &self,
        database: &DatabaseConnection,
        data_directory: &Path,
        local_mac: &str,
        peer_mac: &str,
    ) -> io::Result<(String, Box<dyn BoardIo>)> {
        let established = match enrolled_pair(data_directory, local_mac, peer_mac) {
            Ok((peer_environment, pair)) => {
                dial(&self.host, &peer_environment, |tickets, port| {
                    pair.dial_preview(tickets, port, &self.environment)
                })
                .await
            }
            Err(error) => Err(error),
        };
        let prior_failure = match established {
            Ok(link) => {
                let _ = board_introductions::completed(data_directory, local_mac, peer_mac);
                return Ok(board_stream(link));
            }
            Err(error) => error,
        };
        let Some(offer) = board_introductions::pending(data_directory, local_mac, peer_mac)? else {
            return Err(prior_failure);
        };
        if offer.candidate.environment_id != self.environment
            || EstablishedPair::peer_environment(data_directory, local_mac, peer_mac)?
                .is_some_and(|existing| existing != offer.recipient.environment_id)
            || !eligible_offer(database, local_mac, &offer).await?
        {
            return Err(introduction_refused());
        }
        let offer = &offer;
        let link = dial(
            &self.host,
            &offer.recipient.environment_id,
            |tickets, port| async move {
                // Pairing and fresh tunnel tickets can outlive local Board state.
                // Check the active participants again immediately before offering.
                if !eligible_offer(database, local_mac, offer).await? {
                    return Err(introduction_refused());
                }
                EstablishedPair::enroll_introduced_peer(
                    data_directory,
                    offer.introduction(),
                    &offer.candidate_tag,
                    tickets,
                    port,
                    &self.attempts,
                )
                .await
            },
        )
        .await?;
        let _ = board_introductions::completed(data_directory, local_mac, peer_mac);
        Ok(board_stream(link))
    }

    async fn allow_introduction(
        &self,
        database: &DatabaseConnection,
        local_mac: &str,
        introduction: BoardPeerIntroduction<'_>,
    ) -> io::Result<bool> {
        Ok(introduction.recipient.mac_id == local_mac
            && introduction.recipient.environment_id == self.environment
            && is_sharing(database, local_mac).await?
            && active_mac(database, introduction.issuer.mac_id).await?
            // A certified candidate can contact us before we receive its
            // membership row. A known departure always wins.
            && !ticketry_settings::has_departed(database, introduction.candidate.mac_id)
                .await
                .map_err(io::Error::other)?)
    }

    async fn tickets(&self, peer: &str) -> io::Result<LinkedPeerTunnelTickets> {
        self.host
            .pair_linked_peer(peer)
            .await
            .map_err(io::Error::other)?
            .mint_tunnel_tickets()
            .await
            .map_err(io::Error::other)
    }
}

fn board_stream(
    link: AuthenticatedBoardLink<impl BoardIo + 'static>,
) -> (String, Box<dyn BoardIo>) {
    let (peer, stream) = link.into_parts();
    (peer, Box::new(stream))
}

pub(super) async fn active_mac(database: &DatabaseConnection, mac_id: &str) -> io::Result<bool> {
    Ok(BoardMacEntity::find_by_id(mac_id)
        .one(database)
        .await
        .map_err(io::Error::other)?
        .is_some()
        && !ticketry_settings::has_departed(database, mac_id)
            .await
            .map_err(io::Error::other)?)
}

async fn eligible_offer(
    database: &DatabaseConnection,
    local_mac: &str,
    offer: &board_introductions::BoardIntroductionOffer,
) -> io::Result<bool> {
    Ok(is_sharing(database, local_mac).await?
        && active_mac(database, &offer.issuer.mac_id).await?
        && active_mac(database, &offer.recipient.mac_id).await?)
}

fn introduction_refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Board introduction is no longer eligible",
    )
}

pub(super) async fn dial_command(
    host: &AttachedHost,
    local_environment: &str,
    data_directory: &Path,
    local_mac: &str,
    peer_mac: &str,
) -> io::Result<BoardCommandConnection<impl AsyncRead + AsyncWrite + Unpin + Send + use<>>> {
    let (peer_environment, pair) = enrolled_pair(data_directory, local_mac, peer_mac)?;
    dial(host, &peer_environment, |tickets, port| {
        pair.dial_command_preview(tickets, port, local_environment)
    })
    .await
}

fn enrolled_pair(
    data_directory: &Path,
    local_mac: &str,
    peer_mac: &str,
) -> io::Result<(String, EstablishedPair)> {
    let missing = || {
        io::Error::new(
            io::ErrorKind::NotConnected,
            "Board Mac enrollment is missing",
        )
    };
    let environment = EstablishedPair::peer_environment(data_directory, local_mac, peer_mac)?
        .ok_or_else(missing)?;
    let pair = EstablishedPair::load(
        data_directory,
        local_mac.to_owned(),
        peer_mac.to_owned(),
        &environment,
    )?
    .ok_or_else(missing)?;
    Ok((environment, pair))
}

async fn dial<T, F>(
    host: &AttachedHost,
    peer: &str,
    mut connect: impl FnMut(LinkedPeerTunnelTickets, u16) -> F + Send,
) -> io::Result<T>
where
    F: std::future::Future<Output = io::Result<T>> + Send,
{
    let mut last_error = io::Error::new(io::ErrorKind::NotConnected, "Board Mac is unreachable");
    let session = host
        .pair_linked_peer(peer)
        .await
        .map_err(io::Error::other)?;
    for port in BOARD_LINK_PORTS {
        let tickets = session
            .mint_tunnel_tickets()
            .await
            .map_err(io::Error::other)?;
        match connect(tickets, port).await {
            Ok(link) => return Ok(link),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return Err(error),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

pub(super) async fn is_sharing(database: &DatabaseConnection, local_mac: &str) -> io::Result<bool> {
    let local = ticketry_settings::local_board_actor(database)
        .await
        .map_err(io::Error::other)?;
    if !local.is_some_and(|actor| actor.mac_id == local_mac) {
        return Ok(false);
    }
    Ok(!ticketry_settings::has_departed(database, local_mac)
        .await
        .map_err(io::Error::other)?)
}

async fn preview_people(database: &DatabaseConnection) -> io::Result<Vec<JoinPreviewPerson>> {
    PersonEntity::find()
        .limit(257)
        .all(database)
        .await
        .map(|rows| {
            let mut people: Vec<_> = rows
                .into_iter()
                .map(|person| JoinPreviewPerson {
                    id: person.id,
                    name: person.name,
                })
                .collect();
            people.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
            people
        })
        .map_err(io::Error::other)
}
