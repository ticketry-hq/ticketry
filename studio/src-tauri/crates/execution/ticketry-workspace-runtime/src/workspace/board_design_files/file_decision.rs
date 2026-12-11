//! Decide what one shared path needs on this Mac, from recorded facts and
//! the file this Mac's design root holds now.

use sea_orm::EntityTrait;
use ticketry_entities::BoardDesignFileEntity;

pub(super) type BoardDesignFile = <BoardDesignFileEntity as EntityTrait>::Model;

/// The recorded facts for one shared path, as this Mac last stored them.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Recorded<'a> {
    /// The board's current version, `None` for a deletion.
    pub shared: Option<&'a str>,
    /// The digest this Mac last saw at the path, `None` for no file.
    pub observed: Option<&'a str>,
    /// The design root that observation was made under.
    pub observed_root: Option<&'a str>,
    /// The board version the observed root kept its own differing copy
    /// against, as written by [`declined_marker`].
    pub declined: Option<&'a str>,
}

impl<'a> From<&'a BoardDesignFile> for Recorded<'a> {
    fn from(row: &'a BoardDesignFile) -> Self {
        Self {
            shared: row.content_digest.as_deref(),
            observed: row.local_observed_digest.as_deref(),
            observed_root: row.local_observed_root.as_deref(),
            declined: row.local_declined_digest.as_deref(),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum FileDecision<'a> {
    /// The board and the file agree. `record` is set when this root's
    /// recorded observation is out of date.
    Agreed { record: bool },
    /// A newly chosen folder already holds a differing copy. Keep it, do not
    /// publish it, and record which board version it was kept against.
    Decline,
    /// A local edit or a new local file becomes the board's version.
    Capture,
    /// The kept copy is unchanged and the board still holds the version it
    /// was kept against.
    KeepDeclined,
    /// Write the board's version over the file last observed here.
    Materialize { previous: Option<&'a str> },
}

/// Marks the board version a kept copy was declined against. A declined
/// deletion has no digest, so it is stored as a value no digest can take.
pub(super) fn declined_marker(shared: Option<&str>) -> &str {
    shared.unwrap_or("deleted")
}

pub(super) fn decide<'a>(
    recorded: Option<&Recorded<'a>>,
    root: &str,
    directory_present: bool,
    current: Option<&str>,
) -> FileDecision<'a> {
    let shared = recorded.and_then(|row| row.shared);
    if shared == current {
        let record = recorded.is_some_and(|row| {
            row.observed_root != Some(root) || row.observed != current || row.declined.is_some()
        });
        return FileDecision::Agreed { record };
    }
    let observed_here = recorded.is_some_and(|row| {
        row.observed_root == Some(root) || (row.observed_root.is_none() && row.observed.is_some())
    });
    let previous = recorded
        .filter(|_| observed_here && directory_present)
        .and_then(|row| row.observed);
    if current != previous {
        // Selecting a different checkout does not make its existing files
        // edits to already shared versions.
        return if recorded.is_some() && !observed_here {
            FileDecision::Decline
        } else {
            FileDecision::Capture
        };
    }
    let declined = recorded
        .filter(|_| observed_here)
        .and_then(|row| row.declined);
    if declined == Some(declined_marker(shared)) {
        return FileDecision::KeepDeclined;
    }
    FileDecision::Materialize { previous }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/modules/new/spec/T1";
    const OTHER_ROOT: &str = "/modules/old/spec/T1";

    fn shared_here(observed: &'static str) -> Recorded<'static> {
        Recorded {
            shared: Some("shared"),
            observed: Some(observed),
            observed_root: Some(OTHER_ROOT),
            declined: None,
        }
    }

    #[test]
    fn a_differing_copy_in_a_new_folder_is_kept_then_rejoins_sync() {
        let first = shared_here("shared");
        assert_eq!(
            decide(Some(&first), ROOT, true, Some("kept")),
            FileDecision::Decline
        );

        let declined = Recorded {
            observed: Some("kept"),
            observed_root: Some(ROOT),
            declined: Some(declined_marker(Some("shared"))),
            ..first
        };
        assert_eq!(
            decide(Some(&declined), ROOT, true, Some("kept")),
            FileDecision::KeepDeclined
        );

        let next = Recorded {
            shared: Some("next"),
            ..declined
        };
        assert_eq!(
            decide(Some(&next), ROOT, true, Some("kept")),
            FileDecision::Materialize {
                previous: Some("kept")
            }
        );
        assert_eq!(
            decide(Some(&declined), ROOT, true, Some("edited")),
            FileDecision::Capture
        );
        assert_eq!(
            decide(Some(&next), ROOT, true, Some("next")),
            FileDecision::Agreed { record: true }
        );
    }

    #[test]
    fn a_kept_copy_survives_a_board_deletion_until_the_board_changes_again() {
        let deleted = Recorded {
            shared: None,
            ..shared_here("shared")
        };
        assert_eq!(
            decide(Some(&deleted), ROOT, true, Some("kept")),
            FileDecision::Decline
        );
        let declined = Recorded {
            observed: Some("kept"),
            observed_root: Some(ROOT),
            declined: Some(declined_marker(None)),
            ..deleted
        };
        assert_eq!(
            decide(Some(&declined), ROOT, true, Some("kept")),
            FileDecision::KeepDeclined
        );
    }

    #[test]
    fn a_new_folder_without_the_file_receives_the_board_version() {
        let row = shared_here("shared");
        assert_eq!(
            decide(Some(&row), ROOT, true, None),
            FileDecision::Materialize { previous: None }
        );
        assert_eq!(
            decide(Some(&row), ROOT, false, None),
            FileDecision::Materialize { previous: None }
        );
    }

    #[test]
    fn local_edits_and_new_files_are_captured() {
        assert_eq!(decide(None, ROOT, true, Some("new")), FileDecision::Capture);
        let here = Recorded {
            observed_root: Some(ROOT),
            ..shared_here("shared")
        };
        assert_eq!(
            decide(Some(&here), ROOT, true, Some("edited")),
            FileDecision::Capture
        );
        assert_eq!(decide(Some(&here), ROOT, true, None), FileDecision::Capture);
        assert_eq!(
            decide(Some(&here), ROOT, true, Some("shared")),
            FileDecision::Agreed { record: false }
        );
    }

    #[test]
    fn a_peer_version_replaces_an_unchanged_file() {
        let here = Recorded {
            shared: Some("peer"),
            observed: Some("before"),
            observed_root: Some(ROOT),
            declined: None,
        };
        assert_eq!(
            decide(Some(&here), ROOT, true, Some("before")),
            FileDecision::Materialize {
                previous: Some("before")
            }
        );
    }
}
