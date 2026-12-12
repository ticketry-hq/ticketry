use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, EntityTrait};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use ticketry_entities::BoardMacEntity;
use ticketry_runs::StatusEventRepository;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{
    acknowledgement::{self, Acknowledgement},
    change::Change,
    join_admission,
    join_enrollment::{self, JoinProvenance},
    payload_framing::{
        read_payload, write_payload, OversizedPayload, MAX_FRAME, MAX_JOIN_OFFER_BYTES,
        MAX_SYNC_ROUND_BYTES,
    },
};

// Protocol 15 carries portable workspace tabs, workflow removals and sprint start stamps.
pub(crate) const PROTOCOL: u32 = 15;

#[derive(Serialize, Deserialize)]
struct Hello {
    protocol: u32,
    mac_id: String,
    #[serde(default)]
    migrations: Vec<String>,
    #[serde(default)]
    files: bool,
    #[serde(default)]
    accepts_remote_launches: bool,
    #[serde(default)]
    joined_through: Option<JoinProvenance>,
    #[serde(default)]
    join_lapsed: bool,
    #[serde(default)]
    join_offer_generation: Option<String>,
}

/// Exchange one bounded batch in each direction over an already authenticated
/// stream. The owning link repeats this while connected; durable receive
/// cursors make a cut connection or lost answer safe to retry after restart.
/// `peer_mac_id` comes from the authenticated link, never its wire greeting.
pub async fn synchronize<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer_mac_id: &str,
    stream: &mut S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    synchronize_inner(database, events, peer_mac_id, stream, None).await
}

/// A stream whose standard authenticated batch completed. Both peer
/// compositions must support the same subsequent domain exchange.
pub struct AuthenticatedBoardExchange<'a, S> {
    stream: &'a mut S,
}

impl<S: AsyncRead + AsyncWrite + Unpin> AuthenticatedBoardExchange<'_, S> {
    pub async fn exchange<T: Serialize, R: DeserializeOwned>(
        &mut self,
        value: &T,
    ) -> Result<R, DbErr> {
        exchange(self.stream, value).await
    }
}

pub async fn synchronize_for_extension<'a, S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer_mac_id: &str,
    stream: &'a mut S,
    files: Option<&crate::BoardBlobStore>,
) -> Result<AuthenticatedBoardExchange<'a, S>, DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    synchronize_inner(database, events, peer_mac_id, stream, files).await?;
    Ok(AuthenticatedBoardExchange { stream })
}

/// Use the same authenticated exchange and then transfer referenced blobs to
/// a store rooted in this installation's data directory.
pub async fn synchronize_with_files<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer_mac_id: &str,
    stream: &mut S,
    files: &crate::BoardBlobStore,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    synchronize_inner(database, events, peer_mac_id, stream, Some(files)).await
}

async fn synchronize_inner<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer_mac_id: &str,
    stream: &mut S,
    files: Option<&crate::BoardBlobStore>,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mac_id = ticketry_settings::local_board_mac_id(database)
        .await?
        .ok_or_else(|| DbErr::Custom("board sharing is not installed".into()))?;
    if let Err(revoked) = crate::membership::require_active(database, &mac_id, peer_mac_id).await {
        if ticketry_settings::has_departed(database, &mac_id).await? {
            refuse_unfinished_join(database, &mac_id, peer_mac_id, stream).await?;
        }
        return Err(revoked);
    }
    let enrollment = join_enrollment::require_route(database, peer_mac_id).await?;
    let finishing_join = enrollment.as_ref().is_some_and(|join| !join.completed);
    let (join_lapsed, join_offer_generation) =
        join_admission::offer_for_peer(database, peer_mac_id).await?;
    let migrations = crate::migration_ledger::applied(database).await?;
    crate::number_authority::require_capture(database, &mac_id).await?;
    let local_hello = Hello {
        protocol: PROTOCOL,
        mac_id: mac_id.clone(),
        migrations: migrations.clone(),
        files: files.is_some(),
        accepts_remote_launches: ticketry_settings::accepts_remote_launches(database).await?,
        joined_through: enrollment.map(|join| join.provenance),
        join_lapsed,
        join_offer_generation,
    };
    let hello: Hello = exchange(stream, &local_hello).await?;
    if hello.mac_id != peer_mac_id || hello.mac_id == mac_id {
        return Err(DbErr::Custom(
            "sync peer identity does not match the authenticated link".into(),
        ));
    }
    if hello.protocol != PROTOCOL || hello.migrations != migrations {
        let older = if hello.protocol < PROTOCOL {
            Some(hello.mac_id.as_str())
        } else if hello.protocol > PROTOCOL {
            Some(mac_id.as_str())
        } else if hello
            .migrations
            .iter()
            .all(|step| migrations.contains(step))
            && hello.migrations.len() < migrations.len()
        {
            Some(hello.mac_id.as_str())
        } else if migrations
            .iter()
            .all(|step| hello.migrations.contains(step))
            && migrations.len() < hello.migrations.len()
        {
            Some(mac_id.as_str())
        } else {
            None
        };
        let label = |id| {
            board_mac_label(
                database,
                id,
                if id == mac_id {
                    "this Mac"
                } else {
                    "the other Mac"
                },
            )
        };
        let message = match older {
            Some(mac) => format!("sync paused: update Ticketry on {}", label(mac).await?),
            None => {
                format!(
                    "sync paused: Ticketry migrations differ on {} and {}",
                    label(mac_id.as_str()).await?,
                    label(peer_mac_id).await?,
                )
            }
        };
        return Err(DbErr::Custom(message));
    }
    if let Some(join) = local_hello
        .joined_through
        .as_ref()
        .filter(|join| finishing_join && join.source_mac == peer_mac_id)
    {
        let replaced = hello
            .join_offer_generation
            .as_ref()
            .is_some_and(|live| live != &join.offer_generation);
        if hello.join_lapsed || replaced {
            join_enrollment::mark_lapsed(database, join).await?;
            return Err(join_enrollment::expired());
        }
    }
    join_admission::admit(
        database,
        &mac_id,
        peer_mac_id,
        hello.joined_through.as_ref(),
    )
    .await?;
    let observation = acknowledgement::observe(database, peer_mac_id).await?;
    let requested: Acknowledgement = exchange(stream, &observation).await?;
    if !(0..=observation.drain_through).contains(&requested.received_through)
        || !(0..=requested.received_through).contains(&requested.settled_through)
        || requested.drain_through < observation.received_through
    {
        return Err(DbErr::Custom("invalid sync cursor".into()));
    }
    let outgoing =
        crate::change_log::after(database, requested.received_through, MAX_FRAME as i64).await?;
    let outgoing = fit_batch(outgoing)?;
    crate::membership::require_active(database, &mac_id, peer_mac_id).await?;
    let incoming: Vec<Change> = exchange_bytes(stream, &outgoing, MAX_SYNC_ROUND_BYTES).await?;
    if incoming.len() > 128
        || incoming
            .windows(2)
            .any(|pair| pair[0].sequence >= pair[1].sequence)
        || incoming
            .first()
            .is_some_and(|change| change.sequence <= observation.received_through)
    {
        return Err(DbErr::Custom("invalid sync batch".into()));
    }
    crate::apply::batch(
        database,
        events,
        peer_mac_id,
        hello.accepts_remote_launches,
        requested,
        hello.joined_through.as_ref(),
        &incoming,
    )
    .await?;
    crate::membership::require_active(database, &mac_id, peer_mac_id).await?;
    if let Some(files) = files.filter(|_| hello.files) {
        crate::blob_transfer::exchange(database, events, files, stream).await?;
        crate::expire_design_files::expire_board_design_files(database, files).await?;
    }
    Ok(())
}

/// A Mac that left can never finish a join it offered. Greet a peer that
/// still holds one of its offers with `join_lapsed`, so an unfinished joiner
/// lapses instead of waiting on this Mac forever. Every other peer is refused
/// before any exchange, and nothing follows the greeting.
async fn refuse_unfinished_join<S>(
    database: &DatabaseConnection,
    mac_id: &str,
    peer_mac_id: &str,
    stream: &mut S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (_, offer) = crate::join_pin::offer_state(database, peer_mac_id).await?;
    if matches!(offer, crate::join_pin::OfferState::None) {
        return Ok(());
    }
    let refusal = Hello {
        protocol: PROTOCOL,
        mac_id: mac_id.to_owned(),
        migrations: crate::migration_ledger::applied(database).await?,
        files: false,
        accepts_remote_launches: false,
        joined_through: None,
        join_lapsed: true,
        join_offer_generation: None,
    };
    // The peer may refuse first; the revocation is still this Mac's answer.
    let _ = exchange::<_, _, Hello>(stream, &refusal).await;
    Ok(())
}

pub(crate) async fn board_mac_label(
    database: &impl ConnectionTrait,
    mac_id: &str,
    fallback: &str,
) -> Result<String, DbErr> {
    let mac = BoardMacEntity::find_by_id(mac_id).one(database).await?;
    Ok(mac
        .map(|mac| mac.name)
        .unwrap_or_else(|| fallback.to_owned()))
}

async fn exchange<S, T, R>(stream: &mut S, value: &T) -> Result<R, DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
    T: Serialize,
    R: DeserializeOwned,
{
    let bytes = serde_json::to_vec(value).map_err(invalid)?;
    exchange_bytes(stream, &bytes, MAX_FRAME).await
}

fn fit_batch(changes: Vec<Change>) -> Result<Vec<u8>, DbErr> {
    let mut payload = vec![b'['];
    for change in changes {
        let encoded = serde_json::to_vec(&change).map_err(invalid)?;
        if payload.len() > 1 {
            if payload.len() + encoded.len() + 2 > MAX_FRAME {
                break;
            }
            payload.push(b',');
        }
        payload.extend(encoded);
    }
    payload.push(b']');
    Ok(payload)
}

async fn exchange_bytes<S, R>(stream: &mut S, bytes: &[u8], limit: usize) -> Result<R, DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
    R: DeserializeOwned,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let (_, received) = futures_util::future::try_join(
        write_payload(&mut writer, bytes, limit),
        read_payload(&mut reader, limit),
    )
    .await
    .map_err(link_error)?;
    serde_json::from_slice(&received).map_err(invalid)
}

/// Send a serialized offer on a stream admitted for an initial Board join.
pub async fn write_board_join_offer<W, T>(writer: &mut W, offer: &T) -> Result<(), DbErr>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let bytes = serde_json::to_vec(offer).map_err(invalid)?;
    write_payload(writer, &bytes, MAX_JOIN_OFFER_BYTES)
        .await
        .map_err(link_error)
}

/// Receive the offer before the joining Mac starts its local replacement.
pub async fn read_board_join_offer<R, T>(reader: &mut R) -> Result<T, DbErr>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let bytes = read_payload(reader, MAX_JOIN_OFFER_BYTES)
        .await
        .map_err(link_error)?;
    serde_json::from_slice(&bytes).map_err(invalid)
}

fn link_error(error: std::io::Error) -> DbErr {
    match OversizedPayload::within(&error) {
        Some(refusal) => DbErr::Custom(format!("sync refused: {refusal}")),
        None => DbErr::Custom(format!("sync link interrupted: {error}")),
    }
}

fn invalid(error: serde_json::Error) -> DbErr {
    DbErr::Custom(format!("invalid sync frame: {error}"))
}
