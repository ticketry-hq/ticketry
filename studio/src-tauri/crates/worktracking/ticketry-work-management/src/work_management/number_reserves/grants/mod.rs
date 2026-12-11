//! Explicit authority grants. Generic board LWW changes never grant numbers.
//! A grant's serialized form is its persisted record and is compared on
//! replay, so its shape must stay stable.

mod accept;
mod initial_claim;
mod issue;
mod join_receipt;
mod record;
mod refill_need;

use sea_orm::{ConnectionTrait, DbErr};
use serde::{Deserialize, Serialize};

use super::{
    ranges::OrdinaryRange,
    storage::{invalid, local_mac},
};

pub use accept::accept_number_grant;
pub(crate) use accept::accept_number_grant_in;
pub use initial_claim::claim_initial_number_reserves;
pub(crate) use initial_claim::claim_initial_number_reserves_in;
pub use issue::{grant_join_numbers, grant_number_refill, grant_number_remainder};
pub(crate) use issue::{grant_join_numbers_in, refill_for_peer};
pub(crate) use join_receipt::{join_backup_recorded, prior_join, remember_join_backup};
pub use refill_need::number_refill_needed;

/// Persisted and replayable transfer. The board protocol authenticates its sender.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardNumberGrant {
    id: String,
    donor: String,
    recipient: String,
    purpose: GrantPurpose,
    ranges: Vec<OrdinaryRange>,
    overflow: Option<OverflowGrant>,
    remainder: Option<RemainderGrant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum GrantPurpose {
    Join,
    Refill(String),
    Remainder(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OverflowGrant {
    first: String,
    step: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RemainderGrant {
    project_id: String,
    next: i32,
}

/// This Mac's number authority, which only a current board member holds.
async fn owner(db: &impl ConnectionTrait) -> Result<String, DbErr> {
    let mac = local_mac(db)
        .await?
        .ok_or_else(|| invalid("allocator has not joined a board"))?;
    if ticketry_settings::has_departed(db, &mac).await? {
        return Err(invalid("departed Mac cannot grant shared authority"));
    }
    Ok(mac)
}

/// Number tables key projects by their compact identity.
fn project_key(project_id: &str) -> String {
    project_id.replace('-', "")
}

fn validate_envelope(grant: &BoardNumberGrant, donor: &str, recipient: &str) -> Result<(), DbErr> {
    if grant.id.is_empty()
        || donor.is_empty()
        || recipient.is_empty()
        || grant.donor != donor
        || grant.recipient != recipient
        || donor == recipient
    {
        return Err(invalid("grant envelope"));
    }
    Ok(())
}

impl BoardNumberGrant {
    fn payload_matches_purpose(&self) -> bool {
        match &self.purpose {
            GrantPurpose::Join => self.overflow.is_some() && self.remainder.is_none(),
            GrantPurpose::Refill(project) => {
                self.overflow.is_none()
                    && self.remainder.is_none()
                    && self.ranges.len() <= 1
                    && self.ranges.iter().all(|range| &range.project_id == project)
            }
            GrantPurpose::Remainder(project) => {
                self.overflow.is_none()
                    && self.ranges.is_empty()
                    && self
                        .remainder
                        .as_ref()
                        .is_some_and(|tail| &tail.project_id == project)
            }
        }
    }

    pub(in crate::work_management::number_reserves) fn require_exact_refill(
        &self,
        request_id: &str,
        project: &str,
    ) -> Result<(), DbErr> {
        if self.id != request_id
            || self.purpose != GrantPurpose::Refill(project.to_owned())
            || self.ranges.is_empty()
        {
            return Err(invalid("refill reply grant"));
        }
        Ok(())
    }
}
