pub(super) struct Operation {
    pub field: &'static str,
    pub reason: &'static str,
}

pub(super) const LAUNCH_ON_BOARD_MAC: Operation = Operation {
    field: "launch_on_board_mac",
    reason: "Authenticate a caller and commit a durable destination launch before the receiving Mac creates its own local run. Model CRUD cannot coordinate provider and workspace effects.",
};
