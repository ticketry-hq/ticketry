//! Validate and split one witnessed ordinary interval within the writer.

use sea_orm::{ConnectionTrait, DbErr};
use ticketry_entities::{TicketNumber, TICKET_NUMBER_OVERFLOW};

use super::{
    ranges::{store_range, OrdinaryRange},
    storage::{exec, invalid, row},
};

pub(super) async fn transfer_range(
    db: &impl ConnectionTrait,
    donor: &str,
    recipient: &str,
    returned: &OrdinaryRange,
) -> Result<(), DbErr> {
    let OrdinaryRange {
        project_id,
        first,
        last,
    } = returned;
    if *first < 1 || first > last || *last >= TICKET_NUMBER_OVERFLOW {
        return Err(invalid("returned interval"));
    }
    let previous = row(
        db,
        "SELECT first_number, last_number, next_number
           FROM board_number_ranges
          WHERE project_id = ? AND owner_mac = ?
            AND first_number <= ? AND last_number >= ?",
        [
            project_id.as_str().into(),
            donor.into(),
            (*first).into(),
            (*last).into(),
        ],
    )
    .await?
    .ok_or_else(|| invalid("unwitnessed returned interval"))?;
    let boundary: i32 = previous.try_get("", "first_number")?;
    let ending: i32 = previous.try_get("", "last_number")?;
    let next: i32 = previous.try_get("", "next_number")?;
    if next > *first
        || row(
            db,
            "SELECT 1 FROM worktracker_issue
          WHERE project_id = ? AND sequence_id >= ? AND sequence_id <= ? LIMIT 1",
            [
                project_id.as_str().into(),
                TicketNumber::from(*first).into(),
                TicketNumber::from(*last).into(),
            ],
        )
        .await?
        .is_some()
    {
        return Err(invalid("returned interval contains a used number"));
    }

    exec(
        db,
        "DELETE FROM board_number_ranges WHERE project_id = ? AND first_number = ?",
        [project_id.as_str().into(), boundary.into()],
    )
    .await?;
    if boundary < *first {
        // The old prefix can include issued numbers even if this ledger has
        // never seen them. It must stay unavailable to the receiver.
        store_range(db, project_id, donor, boundary, first - 1).await?;
        exec(db,
            "UPDATE board_number_ranges SET next_number = ? WHERE project_id = ? AND first_number = ?",
            [(*first).into(), project_id.as_str().into(), boundary.into()],
        ).await?;
    }
    if *last < ending {
        store_range(db, project_id, donor, last + 1, ending).await?;
    }
    store_range(db, project_id, recipient, *first, *last).await
}
