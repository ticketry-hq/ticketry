//! Domain operations routed through the verified board link.

pub(super) struct DomainOperation {
    pub field: &'static str,
    pub reason: &'static str,
}

pub(super) const MOVE_WORKTREE_CODE: DomainOperation = DomainOperation {
    field: "move_worktree_code",
    reason: "A Move binds a live destination observation to a Git ancestry check, an exact push and a destination fast-forward. A Worktree model write cannot run or verify those effects.",
};
