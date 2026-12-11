pub(crate) mod board_mac;
pub(crate) mod board_module_folder_presence;
pub(crate) mod board_worktree_presence;
pub(crate) mod person;

pub(crate) fn register_read_graph(mut builder: seaography::Builder) -> seaography::Builder {
    // Association owns creation and Mac changes. The Person model has the
    // name-only restricted update documented in the settings crate's audit.
    seaography::register_entity!(builder, person, mutation: false);
    seaography::register_entity!(builder, board_mac, mutation: false);
    // Observed filesystem facts and validated owner-only wire changes are
    // the sole writers. Generated CRUD cannot enforce those two invariants.
    seaography::register_entity!(builder, board_worktree_presence, mutation: false);
    seaography::register_entity!(builder, board_module_folder_presence, mutation: false);
    builder
}
