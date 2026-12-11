//! Worktree capability: creating, inspecting, discarding, and tracking git worktrees.

pub(crate) mod changes;
pub(crate) mod create;
pub(crate) mod discard;
pub(crate) mod facts;
mod index;
pub(crate) mod integrated;
pub(crate) mod operations;
pub(crate) mod persistence;
pub(crate) mod provenance;
pub(crate) mod status;
pub(crate) mod t3_adoption;
pub(crate) mod move_code;

mod edition_policy;
