//! Design-directory files that follow a ticket between Board Macs.
//!
//! The board journal carries a whole file version per ticket and relative
//! path; this Mac writes and reads the bytes under its own Module folder and
//! keeps the existing document registry current. One pass is split by what
//! each part decides:
//!
//! * [`reconcile`] runs one pass per Board Mac and finds each ticket's root.
//! * [`ticket_files`] walks one ticket's paths and refreshes its registry.
//! * [`ticket_survey`] lists and observes those paths off the async threads.
//! * [`file_decision`] decides what one path needs, from facts alone.
//! * [`capture`] records a local version after re-reading the row.
//! * [`observations`] records what this Mac's root holds.
//! * [`local_files`] and [`materialization`] read and write the files.
//! * [`remembered_digests`] spares an unchanged file from being read again.
//! * [`oversized`] records a file that stays on this Mac in ticket history.
//! * [`pass_lock`] keeps passes for one Board Mac from overlapping.
//! * [`watch`] runs passes on a timer and when a Module folder is chosen.

mod capture;
mod file_decision;
mod local_files;
mod materialization;
mod observations;
mod oversized;
mod pass_lock;
mod reconcile;
mod remembered_digests;
mod ticket_files;
mod ticket_survey;
mod watch;

pub use reconcile::reconcile_board_design_files;
pub use watch::watch_board_design_files;
