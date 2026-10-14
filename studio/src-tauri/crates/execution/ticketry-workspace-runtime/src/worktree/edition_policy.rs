//! Compiled policy for rows retained from the Core edition.
use sea_orm::{ColumnTrait, Condition};
use ticketry_entities::worktree;

pub(super) fn run_worktrees_enabled() -> bool {
    ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns)
}

pub(super) fn protected(ephemeral: bool) -> bool {
    ephemeral && !run_worktrees_enabled()
}

pub(super) fn visible_rows() -> Condition {
    if run_worktrees_enabled() {
        Condition::all()
    } else {
        Condition::all().add(worktree::Column::Ephemeral.eq(false))
    }
}
