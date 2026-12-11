//! Board membership operations derive their author from the local backend.

use seaography::{
    async_graphql::{Context, Error, Result},
    CustomFields,
};

use crate::work_management::{board_membership, graphql::command_database};

pub(super) struct BoardMembershipMutations;

#[CustomFields]
impl BoardMembershipMutations {
    async fn leave_shared_board(ctx: &Context<'_>) -> Result<bool> {
        board_membership::leave_board(command_database(ctx)?)
            .await
            .map_err(|error| Error::new(error.to_string()))
    }

    async fn remove_board_mac(ctx: &Context<'_>, mac_id: String) -> Result<bool> {
        board_membership::remove_board_mac(command_database(ctx)?, &mac_id)
            .await
            .map_err(|error| Error::new(error.to_string()))
    }
}
