//! Issuing grants from this Mac's authority. The donor's loss of authority and
//! the grant record commit together; a replayed request returns that record.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbErr, EntityTrait, QueryOrder,
    QuerySelect,
};
use ticketry_entities::project;

use crate::work_management::database::begin_write;

use super::{
    super::{
        progression,
        ranges::{grant_range, reserve_for_peer, set_remainder},
        storage::{invalid, row},
    },
    owner, project_key,
    record::{persisted, remember},
    validate_envelope, BoardNumberGrant, GrantPurpose, OverflowGrant, RemainderGrant,
};

/// Reserve the peer's ranges and split the donor's overflow band in one commit.
pub async fn grant_join_numbers(
    db: &DatabaseConnection,
    request_id: &str,
    recipient: &str,
) -> Result<BoardNumberGrant, DbErr> {
    let tx = begin_write(db).await?;
    let grant = grant_join_numbers_in(&tx, request_id, recipient).await?;
    tx.commit().await?;
    Ok(grant)
}

pub(crate) async fn grant_join_numbers_in(
    tx: &DatabaseTransaction,
    request_id: &str,
    recipient: &str,
) -> Result<BoardNumberGrant, DbErr> {
    let donor = owner(tx).await?;
    let (mut grant, replay) =
        grant_for(tx, request_id, &donor, recipient, GrantPurpose::Join).await?;
    if replay {
        return Ok(grant);
    }
    if row(
        tx,
        "SELECT 1 FROM board_number_bands WHERE owner_mac=?",
        [recipient.into()],
    )
    .await?
    .is_some()
    {
        return Err(invalid("recipient already has an overflow band"));
    }
    let (kept, given) = progression::read(tx, &donor).await?.split();
    progression::store(tx, &donor, &kept).await?;
    progression::store(tx, recipient, &given).await?;
    grant.overflow = Some(OverflowGrant {
        first: given.first.to_string(),
        step: given.step.to_string(),
    });
    let project_ids = project::Entity::find()
        .select_only()
        .column(project::Column::Id)
        .order_by_asc(project::Column::Id)
        .into_tuple::<String>()
        .all(tx)
        .await?;
    for project_id in project_ids {
        if let Some(range) = grant_range(tx, &donor, recipient, &project_id).await? {
            grant.ranges.push(range);
        }
    }
    remember(tx, &grant).await?;
    Ok(grant)
}

/// A reachable Mac may grant its unassigned tail or a range of its unused numbers.
pub async fn grant_number_refill(
    db: &DatabaseConnection,
    request_id: &str,
    project_id: &str,
    recipient: &str,
) -> Result<BoardNumberGrant, DbErr> {
    let project_id = project_key(project_id);
    let tx = begin_write(db).await?;
    let donor = owner(&tx).await?;
    let purpose = GrantPurpose::Refill(project_id.clone());
    let mut draft = match Draft::open(tx, donor, request_id, recipient, purpose).await? {
        Opened::Replayed(grant) => return Ok(grant),
        Opened::Fresh(draft) => draft,
    };
    if let Some(range) = grant_range(&draft.tx, &draft.donor, recipient, &project_id).await? {
        draft.grant.ranges.push(range);
    }
    draft.issue().await
}

/// Transfer a project's ungranted ordinary tail to a different Mac.
pub async fn grant_number_remainder(
    db: &DatabaseConnection,
    request_id: &str,
    project_id: &str,
    recipient: &str,
) -> Result<BoardNumberGrant, DbErr> {
    let project_id = project_key(project_id);
    let tx = begin_write(db).await?;
    let donor = owner(&tx).await?;
    let purpose = GrantPurpose::Remainder(project_id.clone());
    let mut draft = match Draft::open(tx, donor, request_id, recipient, purpose).await? {
        Opened::Replayed(grant) => return Ok(grant),
        Opened::Fresh(draft) => draft,
    };
    let next = row(
        &draft.tx,
        "SELECT next_number FROM board_number_remainders WHERE project_id=? AND owner_mac=?",
        [project_id.as_str().into(), draft.donor.as_str().into()],
    )
    .await?
    .ok_or_else(|| invalid("remainder owner"))?
    .try_get("", "next_number")?;
    set_remainder(&draft.tx, recipient, &project_id, next).await?;
    draft.grant.remainder = Some(RemainderGrant { project_id, next });
    draft.issue().await
}

// This path is deliberately separate from the explicit
// repartition operation because an automatic request cannot drain a peer.
// Its project identity comes from a stored refill request and is used as is.
pub(crate) async fn refill_for_peer(
    db: &DatabaseConnection,
    request_id: &str,
    project_id: &str,
    recipient: &str,
) -> Result<Option<BoardNumberGrant>, DbErr> {
    let tx = begin_write(db).await?;
    let donor = super::super::refill::active_pair(&tx, recipient).await?;
    let purpose = GrantPurpose::Refill(project_id.to_owned());
    let mut draft = match Draft::open(tx, donor, request_id, recipient, purpose).await? {
        Opened::Replayed(grant) => return Ok(Some(grant)),
        Opened::Fresh(draft) => draft,
    };
    let Some(range) = reserve_for_peer(&draft.tx, &draft.donor, recipient, project_id).await?
    else {
        return Ok(None);
    };
    draft.grant.ranges.push(range);
    draft.issue().await.map(Some)
}

/// A fresh grant drafted in its own write transaction.
struct Draft {
    tx: DatabaseTransaction,
    donor: String,
    grant: BoardNumberGrant,
}

enum Opened {
    Replayed(BoardNumberGrant),
    Fresh(Draft),
}

impl Draft {
    async fn open(
        tx: DatabaseTransaction,
        donor: String,
        request_id: &str,
        recipient: &str,
        purpose: GrantPurpose,
    ) -> Result<Opened, DbErr> {
        let (grant, replay) = grant_for(&tx, request_id, &donor, recipient, purpose).await?;
        Ok(if replay {
            Opened::Replayed(grant)
        } else {
            Opened::Fresh(Draft { tx, donor, grant })
        })
    }

    /// Record the filled grant and commit it with the donor's changes.
    async fn issue(self) -> Result<BoardNumberGrant, DbErr> {
        remember(&self.tx, &self.grant).await?;
        self.tx.commit().await?;
        Ok(self.grant)
    }
}

async fn grant_for(
    db: &impl ConnectionTrait,
    id: &str,
    donor: &str,
    recipient: &str,
    purpose: GrantPurpose,
) -> Result<(BoardNumberGrant, bool), DbErr> {
    if ticketry_settings::has_departed(db, recipient).await? {
        return Err(invalid("rejoining requires a fresh Board Mac enrollment"));
    }
    let previous = persisted(db, id).await?;
    let replay = previous.is_some();
    let grant = previous.unwrap_or_else(|| BoardNumberGrant {
        id: id.into(),
        donor: donor.into(),
        recipient: recipient.into(),
        purpose: purpose.clone(),
        ranges: Vec::new(),
        overflow: None,
        remainder: None,
    });
    validate_envelope(&grant, donor, recipient)?;
    if purpose != grant.purpose {
        return Err(invalid("grant purpose"));
    }
    Ok((grant, replay))
}
