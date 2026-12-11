mod actor;
mod assignment;
pub(crate) mod graphql;
mod identity;
mod legacy_preferences;
mod membership;
pub(crate) mod preferences;
mod provider_activation;
mod schema;

pub use actor::{board_actor_for_mac, local_board_actor, BoardActor};
pub use assignment::{
    assign_board_person, assign_board_person_in, checked_name as checked_board_name,
    BoardPersonChoice,
};
pub use identity::{initialize_board_mac_identity, local_board_mac_id};
pub use membership::{
    departed_board_mac_ids, has_departed, install as install_board_membership_schema,
    shares_active_board, MIGRATION_ID as BOARD_MEMBERSHIP_MIGRATION_ID,
};
pub use preferences::PERSONAL_PREFERENCE_KEYS;
pub use provider_activation::{current_provider_activation, current_provider_is_active, provider_activation_for_person};
pub use schema::install as install_board_people_schema;
