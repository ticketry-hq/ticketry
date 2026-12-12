#![deny(private_bounds, private_interfaces)]

//! Durable board replication below the app tier. No window or network listener.
//! Transport supplies a two-way byte stream after authenticating its peer.
//!
//! The replica applier is the only classified writer. Public authored
//! mutations remain on their Seaography model boundaries.
//!
//! ```compile_fail
//! use ticketry_board_sync::apply::classified_write::write;
//! ```

mod acknowledgement;
mod apply;
mod apply_attachments;
mod apply_preferences;
mod apply_work_item;
mod blob_store;
mod blob_transfer;
mod capture;
mod catalog_collision;
mod change;
mod change_log;
mod classification;
mod clock;
mod design_file_identity;
mod expire_design_files;
mod history;
mod identity;
mod join_admission;
mod join_enrollment;
mod join_pin;
mod journal_retention;
mod journal_status;
mod membership;
mod migration_ledger;
mod number_authority;
mod order;
mod payload_framing;
mod run_presence;
mod schema;
mod session;
mod snapshot;
mod sprint_start;
mod work_item_state_stamp;
mod workspace_presence;
mod workspace_remote;
mod workspace_tabs;

pub use apply::replace_board_in;
pub use apply_attachments::append_attachments_changed;
pub use blob_store::{BoardBlobStore, MAX_BOARD_FILE_BYTES};
pub use clock::{read_wall_clock, set_wall_clock_override};
pub use design_file_identity::{
    board_design_file_id, valid_relative_path as valid_board_relative_path,
};
pub use expire_design_files::{expire_board_design_files, retain_replaced_design_file};
pub use join_enrollment::board_join_lapsed;
pub use journal_status::{
    board_journal_status, BoardJournalStatus, JoinProgress, JournalWait, JournalWaitReason,
};
pub use run_presence::{install_capture as refresh_board_run_capture, mark_peer_unreachable};
pub use schema::{initialize_clock, install, install_in, refresh_after_migrations};
pub use session::{
    read_board_join_offer, synchronize, synchronize_for_extension, synchronize_with_files,
    write_board_join_offer, AuthenticatedBoardExchange,
};
pub use snapshot::{snapshot_for_join, snapshot_for_join_in, JoinSnapshot};
pub use work_item_state_stamp::{work_item_state_stamp, WorkItemStateStamp};
pub use workspace_presence::captured_workspace_owner;
pub use workspace_remote::board_repository_address;

pub use order::{stage_integer_order, IntegerOrder};
