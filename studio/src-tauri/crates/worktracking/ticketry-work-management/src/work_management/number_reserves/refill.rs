//! One bounded round of automatic reserve replenishment.
//! The authenticated Work Management board link owns calling this phase.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, QueryOrder};
use serde::{Deserialize, Serialize};
use ticketry_entities::{project, TICKET_NUMBER_OVERFLOW};
use ticketry_runs::StatusEventRepository;
use tokio::io::{AsyncRead, AsyncWrite};
use uuid::Uuid;

use crate::work_management::database::begin_write;

use super::{
    grants::{accept_number_grant_in, refill_for_peer, BoardNumberGrant},
    ranges::available_reserve,
    storage::{exec, invalid, local_mac, row},
};

const MAX_REQUESTS: usize = 16;
pub const NUMBER_REFILL_MIGRATION_ID: &str = "20261210-0083-board-number-refill-requests";

/// Both controllers opt into one refill round after the authenticated board
/// batch. Ordinary creation never needs a connected controller.
pub async fn synchronize_board_with_number_refills<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer_mac_id: &str,
    stream: &mut S,
    files: Option<&ticketry_board_sync::BoardBlobStore>,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut exchange = ticketry_board_sync::synchronize_for_extension(
        database,
        events,
        peer_mac_id,
        stream,
        files,
    )
    .await?;
    let outgoing = requests(database, peer_mac_id).await?;
    let incoming: Vec<RefillRequest> = exchange.exchange(&outgoing).await?;
    let replies = answer(database, peer_mac_id, incoming).await?;
    let received: Vec<RefillReply> = exchange.exchange(&replies).await?;
    accept(database, peer_mac_id, &outgoing, received).await
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct RefillRequest {
    id: Uuid,
    project: Uuid,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RefillReply {
    request: RefillRequest,
    grant: Option<BoardNumberGrant>,
}

pub async fn install_number_refill_schema(db: &DatabaseConnection) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_number_refill_requests (
            project_id TEXT NOT NULL,
            donor_mac TEXT NOT NULL,
            request_id TEXT NOT NULL UNIQUE,
            PRIMARY KEY(project_id, donor_mac)
        );
        CREATE TABLE IF NOT EXISTS board_number_refill_rotation (
            donor_mac TEXT NOT NULL PRIMARY KEY,
            after_project TEXT NOT NULL
        );",
    )
    .await?;
    Ok(())
}

async fn requests(db: &DatabaseConnection, donor: &str) -> Result<Vec<RefillRequest>, DbErr> {
    let tx = begin_write(db).await?;
    let mac = active_pair(&tx, donor).await?;
    let pending = tx
        .query_all_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            "SELECT project_id, request_id FROM board_number_refill_requests
         WHERE donor_mac=? ORDER BY project_id LIMIT ?",
            [donor.into(), (MAX_REQUESTS as i64).into()],
        ))
        .await?;
    let mut requests = pending
        .iter()
        .map(|request| {
            let id: String = request.try_get("", "request_id")?;
            let project: String = request.try_get("", "project_id")?;
            Ok(RefillRequest {
                id: uuid(&id)?,
                project: uuid(&project)?,
            })
        })
        .collect::<Result<Vec<_>, DbErr>>()?;
    let after = row(
        &tx,
        "SELECT after_project FROM board_number_refill_rotation WHERE donor_mac=?",
        [donor.into()],
    )
    .await?
    .map(|entry| entry.try_get::<String>("", "after_project"))
    .transpose()?;
    let mut projects = project::Entity::find()
        .order_by_asc(project::Column::Id)
        .all(&tx)
        .await?;
    if let Some(after) = after {
        let first = projects.partition_point(|project| project.id <= after);
        projects.rotate_left(first);
    }
    let mut last_requested = None;
    for project in projects {
        if requests.len() >= MAX_REQUESTS {
            break;
        }
        let row_id = project.id;
        let project = uuid(&row_id)?;
        if requests.iter().any(|request| request.project == project) {
            continue;
        }
        let project_key = project.simple().to_string();
        if !needs_remote_refill(&tx, &mac, &project_key).await? {
            continue;
        }
        let request_id = Uuid::new_v4();
        exec(
            &tx,
            "INSERT INTO board_number_refill_requests (project_id, donor_mac, request_id) VALUES (?, ?, ?)",
            [project_key.into(), donor.into(), request_id.simple().to_string().into()],
        ).await?;
        requests.push(RefillRequest {
            id: request_id,
            project,
        });
        last_requested = Some(row_id);
    }
    if let Some(last) = last_requested {
        exec(
            &tx,
            "INSERT INTO board_number_refill_rotation(donor_mac, after_project) VALUES (?, ?)
             ON CONFLICT(donor_mac) DO UPDATE SET after_project = excluded.after_project",
            [donor.into(), last.into()],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(requests)
}

async fn answer(
    db: &DatabaseConnection,
    requester: &str,
    requests: Vec<RefillRequest>,
) -> Result<Vec<RefillReply>, DbErr> {
    let unique_ids = requests
        .iter()
        .map(|request| request.id)
        .collect::<std::collections::HashSet<_>>();
    let unique_projects = requests
        .iter()
        .map(|request| request.project)
        .collect::<std::collections::HashSet<_>>();
    if requests.len() > MAX_REQUESTS
        || unique_ids.len() != requests.len()
        || unique_projects.len() != requests.len()
    {
        return Err(invalid("refill request frame"));
    }
    active_pair(db, requester).await?;
    let mut replies = Vec::with_capacity(requests.len());
    for request in requests {
        let grant = refill_for_peer(
            db,
            &request.id.simple().to_string(),
            &request.project.simple().to_string(),
            requester,
        )
        .await?;
        replies.push(RefillReply { request, grant });
    }
    Ok(replies)
}

async fn accept(
    db: &DatabaseConnection,
    donor: &str,
    requested: &[RefillRequest],
    replies: Vec<RefillReply>,
) -> Result<(), DbErr> {
    if requested.len() != replies.len()
        || !requested
            .iter()
            .zip(&replies)
            .all(|(expected, reply)| expected == &reply.request)
    {
        return Err(invalid("refill reply frame"));
    }
    let tx = begin_write(db).await?;
    let mac = active_pair(&tx, donor).await?;
    for RefillReply { request, grant } in replies {
        let id = request.id.simple().to_string();
        let project = request.project.simple().to_string();
        if let Some(grant) = grant {
            // Purpose check excludes join, ownership transfer and grants for
            // an unrelated request, even if that grant is otherwise valid.
            grant.require_exact_refill(&id, &project)?;
            accept_number_grant_in(&tx, &mac, donor, &grant).await?;
        }
        // A negative answer has no authority to replay. Future polls may
        // start a new episode. A dropped reply leaves this row untouched.
        exec(
            &tx,
            "DELETE FROM board_number_refill_requests
             WHERE donor_mac=? AND project_id=? AND request_id=?",
            [donor.into(), project.into(), id.into()],
        )
        .await?;
    }
    tx.commit().await
}

async fn needs_remote_refill(
    db: &impl ConnectionTrait,
    mac: &str,
    project: &str,
) -> Result<bool, DbErr> {
    let available = available_reserve(db, mac, project).await?;
    let has_tail = row(
        db,
        "SELECT 1 FROM board_number_remainders
         WHERE project_id=? AND owner_mac=? AND next_number < ?",
        [project.into(), mac.into(), TICKET_NUMBER_OVERFLOW.into()],
    )
    .await?
    .is_some();
    Ok(available <= i64::from(super::storage::RESERVE / 2) && !has_tail)
}

pub(super) async fn active_pair(db: &impl ConnectionTrait, peer: &str) -> Result<String, DbErr> {
    let mac = local_mac(db)
        .await?
        .ok_or_else(|| invalid("refill local authority"))?;
    if mac == peer
        || ticketry_settings::has_departed(db, &mac).await?
        || ticketry_settings::has_departed(db, peer).await?
        || ticketry_settings::board_actor_for_mac(db, peer)
            .await?
            .is_none()
    {
        return Err(invalid("refill member"));
    }
    Ok(mac)
}

fn uuid(value: &str) -> Result<Uuid, DbErr> {
    Uuid::parse_str(value).map_err(|_| invalid("refill identifier"))
}
