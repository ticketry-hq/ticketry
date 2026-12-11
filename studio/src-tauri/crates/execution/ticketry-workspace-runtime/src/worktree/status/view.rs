//! The discriminated status contract Studio renders.
//!
//! Absence is data. `none` means the Work Item could have a worktree and does
//! not, so creation can be offered; `no_repo` means it never could, so no
//! control is offered at all; `worktree` carries the live Git facts. Every
//! answer names both the requested Work Item and the nearest owner, so a
//! child can show that it is looking at a shared checkout.

use seaography::CustomOutputType;
use serde::Serialize;

use super::live_facts::LiveFacts;
use super::owner::WorktreeOwner;

pub(crate) const KIND_NONE: &str = "none";
pub(crate) const KIND_NO_REPO: &str = "no_repo";
pub(crate) const KIND_WORKTREE: &str = "worktree";

#[derive(Clone, Debug, PartialEq, Serialize, CustomOutputType)]
pub struct WorktreeStatusView {
    /// `none`, `no_repo`, or `worktree`.
    pub kind: String,
    pub task_id: String,
    pub top_level_task_id: String,
    pub is_shared: bool,
    pub branch: Option<String>,
    pub base_branch: Option<String>,
    /// The recorded commit from which this worktree was created.
    pub base_commit: Option<String>,
    pub path: Option<String>,
    /// The durable lifecycle state: `active`, `conflict`, or `integrated`.
    /// Live Git conflicts refine usable records; `integrated` is retained.
    pub state: Option<String>,
    pub clean: Option<bool>,
    pub dirty: Option<bool>,
    pub ahead: Option<i32>,
    pub behind: Option<i32>,
    pub conflict: Option<bool>,
    /// Whether the recorded checkout is still on disk and answering Git.
    pub checkout_present: Option<bool>,
    pub ephemeral: bool,
    /// A confirmed local adoption receipt belongs to this indexed checkout.
    pub adopted_from_t3: bool,
    pub reason: Option<String>,
}

impl WorktreeStatusView {
    pub(super) fn none(owner: &WorktreeOwner) -> Self {
        Self::absent(owner, KIND_NONE, None)
    }

    pub(super) fn no_repository(owner: &WorktreeOwner, reason: &str) -> Self {
        Self::absent(owner, KIND_NO_REPO, Some(reason.to_owned()))
    }

    pub(super) fn worktree(
        owner: &WorktreeOwner,
        row: &ticketry_entities::worktree::Model,
        facts: LiveFacts,
        adopted_from_t3: bool,
    ) -> Self {
        Self {
            kind: KIND_WORKTREE.to_owned(),
            task_id: owner.requested_task_id.clone(),
            top_level_task_id: owner.top_level_task_id.clone(),
            is_shared: owner.is_shared,
            branch: Some(row.branch.clone()),
            base_branch: Some(row.base_branch.clone()),
            base_commit: Some(row.base_commit.clone()),
            path: Some(row.path.clone()),
            state: Some(
                if row.status == "integrated" {
                    "integrated"
                } else if facts.conflict {
                    "conflict"
                } else {
                    "active"
                }
                .to_owned(),
            ),
            clean: Some(facts.clean),
            dirty: Some(facts.dirty),
            ahead: Some(facts.ahead),
            behind: Some(facts.behind),
            conflict: Some(facts.conflict),
            checkout_present: Some(facts.checkout_present),
            ephemeral: row.ephemeral,
            adopted_from_t3,
            reason: None,
        }
    }

    fn absent(owner: &WorktreeOwner, kind: &str, reason: Option<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            task_id: owner.requested_task_id.clone(),
            top_level_task_id: owner.top_level_task_id.clone(),
            is_shared: owner.is_shared,
            branch: None,
            base_branch: None,
            base_commit: None,
            path: None,
            state: None,
            clean: None,
            dirty: None,
            ahead: None,
            behind: None,
            conflict: None,
            checkout_present: None,
            ephemeral: false,
            adopted_from_t3: false,
            reason,
        }
    }
}
