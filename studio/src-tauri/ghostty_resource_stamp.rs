//! Identifies the libghostty resources staged beside an unbundled binary, so an
//! unchanged set is not copied again on every build.

use std::fs;
use std::io;
use std::path::Path;

/// Changes whenever the pinned revision, the prepared library's recipe, the
/// terminal configuration, or the name or size of a resource file changes.
pub(crate) fn resource_stamp(vendor: &Path, configuration: &Path) -> io::Result<String> {
    let revision = fs::read_to_string(vendor.join("REVISION"))?;
    let recipe = fs::read(vendor.join("BUILD_RECIPE")).unwrap_or_default();
    let mut resources = Vec::new();
    list_files(&vendor.join("resources"), "", &mut resources)?;
    resources.sort();
    Ok(format!(
        "revision {}\nconfiguration {:016x}\nresources {:016x}\n",
        revision.trim(),
        digest(&fs::read(configuration)?),
        digest(&[recipe, resources.join("\n").into_bytes()].concat()),
    ))
}

fn list_files(directory: &Path, prefix: &str, found: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            list_files(&entry.path(), &name, found)?;
        } else {
            found.push(format!("{name} {}", entry.metadata()?.len()));
        }
    }
    Ok(())
}

/// FNV-1a. The standard hasher may change between Rust releases.
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::resource_stamp;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn prepared_library(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("ghostty-stamp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (file, contents) in [
            ("REVISION", "332b2ae\n"),
            ("BUILD_RECIPE", "recipe\n"),
            ("resources/ghostty/themes/Dracula", "purple"),
            ("resources/terminfo/78/xterm-ghostty", "entry"),
            ("ticketry-ghostty.conf", "font-size = 13"),
        ] {
            write(&root, file, contents);
        }
        root
    }

    fn write(root: &Path, file: &str, contents: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn stamp(root: &Path) -> String {
        resource_stamp(root, &root.join("ticketry-ghostty.conf")).unwrap()
    }

    #[test]
    fn an_unchanged_library_keeps_its_stamp() {
        let first = prepared_library("first");
        let second = prepared_library("second");
        assert_eq!(stamp(&first), stamp(&second));
        assert!(stamp(&first).starts_with("revision 332b2ae\n"));
        fs::remove_dir_all(first).unwrap();
        fs::remove_dir_all(second).unwrap();
    }

    #[test]
    fn every_staged_input_changes_the_stamp() {
        for (index, (file, contents)) in [
            ("REVISION", "other\n"),
            ("BUILD_RECIPE", "other\n"),
            ("ticketry-ghostty.conf", "font-size = 14"),
            ("resources/ghostty/themes/Dracula", "dark purple"),
            ("resources/ghostty/themes/Nord", "blue"),
        ]
        .into_iter()
        .enumerate()
        {
            let root = prepared_library(&format!("changed-{index}"));
            let before = stamp(&root);
            write(&root, file, contents);
            assert_ne!(before, stamp(&root), "{file}");
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn a_missing_library_has_no_stamp() {
        let missing = Path::new("/nonexistent/libghostty");
        assert!(resource_stamp(missing, missing).is_err());
    }
}
