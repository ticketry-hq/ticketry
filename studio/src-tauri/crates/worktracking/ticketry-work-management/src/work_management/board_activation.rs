//! First activation of a shared board. The caller owns link readiness and
//! starts its listener only after this commit.

use sea_orm::{DatabaseConnection, DbErr};
use ticketry_settings::{
    assign_board_person_in, enable_background_for_board, initialize_board_mac_identity,
    local_board_actor, local_board_mac_id, notify_background_preference_changed,
    set_remote_launch_preference_in, BoardActor, BoardPersonChoice,
};

use super::{database::begin_write, number_reserves::claim_initial_number_reserves_in};

/// Activate replication, own ticket numbers and associate the Mac in one
/// transaction. Retry the same request to recover its existing association.
pub async fn activate_board_sharing(
    database: &DatabaseConnection,
    mac_name: &str,
    person: BoardPersonChoice,
) -> Result<BoardActor, DbErr> {
    activate_board_sharing_with_consent(database, mac_name, person, None).await
}

/// Apply the confirmed local preference with first activation.
pub async fn activate_board_sharing_with_consent(
    database: &DatabaseConnection,
    mac_name: &str,
    person: BoardPersonChoice,
    accepts_remote_launches: Option<bool>,
) -> Result<BoardActor, DbErr> {
    let transaction = begin_write(database).await?;
    let mac_id = local_board_mac_id(&transaction)
        .await?
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if ticketry_settings::has_departed(&transaction, &mac_id).await? {
        return Err(DbErr::Custom(
            "sharing again requires a fresh Board Mac enrollment".into(),
        ));
    }
    initialize_board_mac_identity(&transaction, &mac_id).await?;
    claim_initial_number_reserves_in(&transaction, &mac_id).await?;
    let actor = local_board_actor(&transaction).await?;
    let first_activation = actor.is_none();
    let actor = match actor {
        Some(current) => current,
        None => {
            let actor = assign_board_person_in(&transaction, mac_name, person).await?;
            enable_background_for_board(&transaction).await?;
            if let Some(enabled) = accepts_remote_launches {
                set_remote_launch_preference_in(&transaction, enabled).await?;
            }
            actor
        }
    };
    ticketry_board_sync::install_in(&transaction, &mac_id).await?;
    transaction.commit().await?;
    if first_activation {
        notify_background_preference_changed();
    }
    Ok(actor)
}
