//! The two naming schemes of per-run T3 MCP servers (plan D13, D-84).
//!
//! The built-in server is Ticketry's alone, so its runs are `ticketry-r<n>`.
//! The user's own T3 Code server may be shared by several Ticketry installs,
//! so there each install's runs are `tk<tag>r<n>`, where the tag is
//! [`install_tag`] of its data directory. A scheme matches only its exact
//! prefix followed by ASCII digits, so one install never sees, tombstones or
//! removes another's servers. `<n>` comes from one AUTOINCREMENT sequence
//! shared by both schemes, so a name never repeats inside one install.

use std::path::Path;

use sha2::{Digest, Sha256};

const BUILT_IN_PREFIX: &str = "ticketry-r";

/// The naming scheme of this host's run servers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunServerNames {
    /// `ticketry-r<n>` on the built-in server.
    #[default]
    BuiltIn,
    /// `tk<tag>r<n>` on the user's own T3 Code server.
    Attached { tag: String },
}

impl RunServerNames {
    /// The attached scheme of the install whose data directory is `data_dir`.
    pub fn attached_for(data_dir: &Path) -> Self {
        Self::Attached {
            tag: install_tag(data_dir),
        }
    }

    /// Every name of this scheme starts with this.
    pub fn prefix(&self) -> String {
        match self {
            Self::BuiltIn => BUILT_IN_PREFIX.to_owned(),
            Self::Attached { tag } => format!("tk{tag}r"),
        }
    }

    /// The name of sequence number `seq`.
    pub fn name(&self, seq: i64) -> String {
        format!("{}{seq}", self.prefix())
    }

    /// The sequence number of `name`, when it is a name of this scheme.
    pub(crate) fn sequence_of(&self, name: &str) -> Option<i64> {
        name.strip_prefix(&self.prefix())
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse().ok())
    }
}

/// The first 4 lowercase hex characters of the SHA-256 of the canonical data
/// directory (the path as given when it cannot be canonicalised). Stable for
/// one install, and distinct between installs on one Mac in all but one in
/// 65,536 cases.
pub fn install_tag(data_dir: &Path) -> String {
    let canonical = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let digest = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
    digest[..2].iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(tag: &str) -> RunServerNames {
        RunServerNames::Attached {
            tag: tag.to_owned(),
        }
    }

    #[test]
    fn run_server_names_make_and_read_both_schemes() {
        assert_eq!(RunServerNames::BuiltIn.name(7), "ticketry-r7");
        assert_eq!(RunServerNames::BuiltIn.sequence_of("ticketry-r7"), Some(7));
        assert_eq!(tagged("3fa2").name(1), "tk3fa2r1");
        assert_eq!(tagged("3fa2").sequence_of("tk3fa2r1"), Some(1));
        assert_eq!(tagged("3fa2").sequence_of("tk3fa2r99999"), Some(99999));
    }

    #[test]
    fn run_server_names_never_match_another_scheme_or_tag() {
        let mine = tagged("3fa2");
        for name in [
            "tk3fa2", "tk3fa2r", "tk3fa2r1x", "tk3fa2r-1", "tk3fa2r 1", "tk3fa3r1", "tk3fa20r1",
            "xtk3fa2r1", "ticketry-r1",
        ] {
            assert_eq!(mine.sequence_of(name), None, "{name}");
        }
        for name in ["tk3fa2r1", "ticketry-r", "ticketry-rx", "ticketry-r1a", "ticketry-chat"] {
            assert_eq!(RunServerNames::BuiltIn.sequence_of(name), None, "{name}");
        }
    }

    #[test]
    fn install_tag_is_four_hex_characters_stable_per_folder() {
        let one = tempfile::tempdir().unwrap();
        let tag = install_tag(one.path());
        assert_eq!(tag.len(), 4);
        assert!(tag.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(install_tag(one.path()), tag);
        let dotted = one.path().join("x").join("..");
        std::fs::create_dir(one.path().join("x")).unwrap();
        assert_eq!(install_tag(&dotted), tag, "the canonical path is hashed");
        assert_ne!(
            install_tag(Path::new("/nonexistent/ticketry-a")),
            install_tag(Path::new("/nonexistent/ticketry-b"))
        );
        assert_eq!(
            RunServerNames::attached_for(one.path()),
            RunServerNames::Attached { tag }
        );
    }
}
