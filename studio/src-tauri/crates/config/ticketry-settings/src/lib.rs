#![deny(private_bounds, private_interfaces)]

//! Authored settings persistence installed after the checked desktop handoff.
//!
//! App settings and the provider catalog share the established data directory
//! while Django effects retain read-only access. The pre-Rust `profiles.json`
//! and `features.json` files are read-only history; see
//! [`legacy_profile_files`].

mod adoption;
mod app_setting;
mod app_settings;
mod atomic_json;
mod background_setting;
mod board_join_preparation;
mod board_people;
mod error;
mod global_launch_default;
mod global_mcp_setup;
mod host_boolean;
mod instant_launch;
mod keybindings;
mod launch_choices;
mod legacy_profile_files;
mod ownership_manifest;
mod provider_catalog;
mod provider_catalog_migrations;
mod provider_catalog_provisioning;
mod provider_catalog_read;
mod readiness;
mod remote_launch_setting;
mod resume_point;
mod schema;

use ticketry_entities as entities;

pub use adoption::{
    adopt, preflight, AdoptionEvidence, JsonSourceClassification, SourceClassification,
};
pub use app_settings::{AppSetting, AppSettingRepository, SettingKey, SettingScope};
pub use atomic_json::write_json_atomically;
pub use background_setting::{
    enable_background_for_board, load_background_setting, notify_background_preference_changed,
    watch_background_preference,
};
pub use board_join_preparation::{
    prepared_board_join_identity, save_prepared_board_join_identity_in,
};
pub use board_people::{
    departed_board_mac_ids,
    assign_board_person, assign_board_person_in, board_actor_for_mac, current_provider_activation,
    current_provider_is_active, provider_activation_for_person, has_departed, initialize_board_mac_identity,
    install_board_membership_schema, install_board_people_schema, local_board_actor,
    local_board_mac_id, checked_board_name, shares_active_board, BoardActor, BoardPersonChoice,
    BOARD_MEMBERSHIP_MIGRATION_ID,
    PERSONAL_PREFERENCE_KEYS,
};
pub use error::SettingsPersistenceError;
pub use global_launch_default::{
    parse_global_launch_default, read_global_launch_default, read_launch_default_for_person, GlobalLaunchDefault,
};
pub use global_mcp_setup::{load as load_global_mcp_setup, GlobalMcpSetupDecision};
pub use instant_launch::{
    load as load_instant_launch_settings, load_for_person as load_instant_launch_settings_for_person, read as read_instant_launch_setting,
    InstantLaunchSettings, MAX_INITIAL_PROMPT_CHARACTERS,
};
pub use keybindings::read as read_keybindings;
pub use launch_choices::{
    load as load_launch_choices, FavoriteModel, LaunchAccount, LaunchChoice, LaunchChoices,
    SavedLaunch,
};
pub use legacy_profile_files::read_profile_file;
pub use legacy_profile_files::{ModuleLink, Profile, ProfileCatalog};
pub use ownership_manifest::VERSION as OWNERSHIP_MANIFEST_VERSION;
pub use ownership_manifest::{
    DJANGO_COMPATIBILITY_PORTS, LAUNCH_BINDING_ENTRY_SKILL_LEDGER, LAUNCH_BINDING_PROFILE_LEDGER,
    LAUNCH_BINDING_STAGE_SKILLS_LEDGER, OWNED_ASSETS, OWNED_TABLES,
};
pub use provider_catalog::{
    ProviderCatalog, ProviderCatalogError, ProviderCatalogService, ProviderCatalogUpdate,
};
pub use provider_catalog_migrations::VERSION as PROVIDER_CATALOG_MIGRATIONS_VERSION;
pub use provider_catalog_migrations::{
    install_provider_catalog_migration, provider_catalog_migrations, ProviderCatalogMigration,
};
pub use provider_catalog_provisioning::provision as provision_provider_catalog;
pub use readiness::{
    publish as publish_readiness, published_readiness_is_complete, Slice2Readiness,
};
pub use schema::register as register_graphql;

pub use remote_launch_setting::{
    accepts_remote_launches, require_remote_launch_consent, set_remote_launch_preference_in,
    RemoteLaunchRefusal,
};
