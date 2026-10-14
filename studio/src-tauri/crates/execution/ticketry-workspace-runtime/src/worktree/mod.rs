//! Worktree capability: creating, inspecting, discarding, and tracking git worktrees.

pub(crate) mod changes;
pub(crate) mod create;
pub(crate) mod discard;
pub(crate) mod facts;
pub(crate) mod integrated;
pub(crate) mod operations;
pub(crate) mod persistence;
pub(crate) mod status;

mod edition_policy;
