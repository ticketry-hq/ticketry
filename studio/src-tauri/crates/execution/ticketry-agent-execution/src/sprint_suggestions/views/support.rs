use seaography::async_graphql::{Error, ErrorExtensions};

pub(super) fn error(detail: String) -> Error {
    Error::new(detail).extend_with(|_, e| {
        e.set("code", "sprint_execution_refused");
    })
}

/// Sprint discovery exists only in editions that grant sprint planning. The
/// mutations stay registered everywhere so the SDL is edition-independent;
/// elsewhere they refuse before reading or writing any row.
pub(super) fn refuse_outside_sprint_planning() -> seaography::async_graphql::Result<()> {
    if ticketry_edition::has(ticketry_edition::EditionCapability::SprintPlanning) {
        return Ok(());
    }
    Err(Error::new(format!(
        "Sprint discovery is not available in the {} edition.",
        ticketry_edition::EDITION.name()
    ))
    .extend_with(|_, e| e.set("code", "edition_capability_unavailable")))
}
