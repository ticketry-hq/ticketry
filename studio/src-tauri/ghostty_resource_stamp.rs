//! Stages libghostty's configuration and resources beside an unbundled binary,
//! and stamps them so an unchanged set is not copied again on every build.

use std::fs;
use std::io;
use std::path::Path;

const CONFIGURATION: &str = "ticketry-ghostty.conf";
const RESOURCES: [&str; 2] = ["ghostty", "terminfo"];
const STAMP: &str = "ticketry-ghostty.stamp";

/// Copies everything unless `staged` already holds exactly these files. The
/// stamp is written last, and only when every copied file reads back the same.
pub(crate) fn stage_resources(
    vendor: &Path,
    configuration: &Path,
    staged: &Path,
) -> io::Result<()> {
    let resources = vendor.join("resources");
    let manifest = manifest(configuration, &resources)?;
    let stamp = format!(
        "revision {}\nrecipe {}\n{manifest}",
        fs::read_to_string(vendor.join("REVISION"))?.trim(),
        fs::read_to_string(vendor.join("BUILD_RECIPE"))?.trim(),
    );
    let is_complete = || staged_manifest(staged).is_ok_and(|found| found == manifest);
    let stamp_file = staged.join(STAMP);
    if fs::read_to_string(&stamp_file).is_ok_and(|last| last == stamp) && is_complete() {
        return Ok(());
    }

    // Removed first, so an interrupted copy leaves no stamp behind.
    absent_is_fine(fs::remove_file(&stamp_file))?;
    fs::copy(configuration, staged.join(CONFIGURATION))?;
    for resource in RESOURCES {
        let destination = staged.join(resource);
        absent_is_fine(fs::remove_dir_all(&destination))?;
        copy_directory(&resources.join(resource), &destination)?;
    }
    if !is_complete() {
        return Err(io::Error::other("the staged copy differs from its source"));
    }
    fs::write(&stamp_file, stamp)
}

fn staged_manifest(staged: &Path) -> io::Result<String> {
    manifest(&staged.join(CONFIGURATION), staged)
}

/// One line for each file: its contents' digest and its path.
fn manifest(configuration: &Path, resources: &Path) -> io::Result<String> {
    let mut files = vec![format!(
        "{:016x} {CONFIGURATION}\n",
        digest(&fs::read(configuration)?)
    )];
    for resource in RESOURCES {
        list_files(&resources.join(resource), resource, &mut files)?;
    }
    files[1..].sort();
    Ok(files.concat())
}

fn list_files(directory: &Path, name: &str, files: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = format!("{name}/{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            list_files(&entry.path(), &name, files)?;
        } else {
            files.push(format!(
                "{:016x} {name}\n",
                digest(&fs::read(entry.path())?)
            ));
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

fn absent_is_fine(removal: io::Result<()>) -> io::Result<()> {
    match removal {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn copy_directory(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{stage_resources, STAMP};
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;

    const THEME: &str = "ghostty/themes/Dracula";

    /// A prepared library and an empty directory to stage it into.
    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("ghostty-stamp-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let fixture = Self(root);
            for (file, contents) in [
                ("vendor/REVISION", "332b2ae\n"),
                ("vendor/BUILD_RECIPE", "recipe\n"),
                ("vendor/resources/ghostty/themes/Dracula", "purple"),
                ("vendor/resources/terminfo/78/xterm-ghostty", "entry"),
                ("native.conf", "font-size = 13"),
            ] {
                fixture.write(file, contents);
            }
            fs::create_dir_all(fixture.0.join("staged")).unwrap();
            fixture
        }

        fn write(&self, file: &str, contents: &str) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn stage(&self) -> std::io::Result<()> {
            stage_resources(
                &self.0.join("vendor"),
                &self.0.join("native.conf"),
                &self.0.join("staged"),
            )
        }

        fn staged(&self, file: &str) -> PathBuf {
            self.0.join("staged").join(file)
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.staged(file)).unwrap()
        }

        /// Changes only when the files are copied again.
        fn stamped_at(&self) -> SystemTime {
            modified(&self.staged(STAMP))
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn modified(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    #[test]
    fn an_unchanged_set_is_not_copied_again() {
        let fixture = Fixture::new("unchanged");
        fixture.stage().unwrap();
        assert_eq!(fixture.read(THEME), "purple");
        assert_eq!(fixture.read("terminfo/78/xterm-ghostty"), "entry");
        assert_eq!(fixture.read("ticketry-ghostty.conf"), "font-size = 13");
        assert!(fixture
            .read(STAMP)
            .starts_with("revision 332b2ae\nrecipe recipe\n"));
        let before = fixture.stamped_at();
        fixture.stage().unwrap();
        assert_eq!(fixture.stamped_at(), before);
    }

    #[test]
    fn every_changed_source_is_staged_even_at_the_same_length() {
        let fixture = Fixture::new("source");
        fixture.stage().unwrap();
        for (source, contents, staged) in [
            ("vendor/REVISION", "other12\n", None),
            ("vendor/BUILD_RECIPE", "eciper\n", None),
            (
                "native.conf",
                "font-size = 14",
                Some("ticketry-ghostty.conf"),
            ),
            (
                "vendor/resources/ghostty/themes/Dracula",
                "violet",
                Some(THEME),
            ),
            (
                "vendor/resources/terminfo/78/xterm-ghostty",
                "yrtne",
                Some("terminfo/78/xterm-ghostty"),
            ),
            (
                "vendor/resources/ghostty/themes/Nord",
                "blue",
                Some("ghostty/themes/Nord"),
            ),
        ] {
            let before = fixture.read(STAMP);
            fixture.write(source, contents);
            fixture.stage().unwrap();
            assert_ne!(fixture.read(STAMP), before, "{source}");
            if let Some(staged) = staged {
                assert_eq!(fixture.read(staged), contents, "{source}");
            }
        }
    }

    #[test]
    fn a_damaged_staged_copy_is_repaired() {
        let fixture = Fixture::new("staged");
        fixture.stage().unwrap();
        for file in [THEME, "terminfo/78/xterm-ghostty", "ticketry-ghostty.conf"] {
            let good = fixture.read(file);
            fs::remove_file(fixture.staged(file)).unwrap();
            fixture.stage().unwrap();
            assert_eq!(fixture.read(file), good, "deleted {file}");

            fs::write(fixture.staged(file), "x".repeat(good.len())).unwrap();
            fixture.stage().unwrap();
            assert_eq!(fixture.read(file), good, "edited {file}");
        }
        fixture.write("staged/ghostty/themes/Removed", "left by an older library");
        fixture.stage().unwrap();
        assert!(!fixture.staged("ghostty/themes/Removed").exists());
    }

    #[test]
    fn a_staged_copy_that_cannot_be_removed_is_an_error_without_a_stamp() {
        let fixture = Fixture::new("unremovable");
        fixture.stage().unwrap();
        fixture.write("native.conf", "font-size = 14");
        let themes = fixture.staged("ghostty/themes");
        fs::set_permissions(&themes, fs::Permissions::from_mode(0o555)).unwrap();
        let result = fixture.stage();
        fs::set_permissions(&themes, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert!(!fixture.staged(STAMP).exists());
    }

    #[test]
    fn a_missing_library_is_an_error_without_a_stamp() {
        let fixture = Fixture::new("missing");
        fs::remove_dir_all(fixture.0.join("vendor/resources/terminfo")).unwrap();
        assert!(fixture.stage().is_err());
        assert!(!fixture.staged(STAMP).exists());
    }
}
