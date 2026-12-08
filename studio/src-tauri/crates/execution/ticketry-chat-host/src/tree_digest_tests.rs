use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::*;

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn file(path: &str, mode: u32, bytes: &[u8]) -> TreeEntry {
    TreeEntry { kind: EntryKind::File, mode, size: bytes.len() as u64, sha256: sha(bytes), path: path.to_owned() }
}

fn dir(path: &str) -> TreeEntry {
    TreeEntry { kind: EntryKind::Dir, mode: 0o755, size: 0, sha256: [0; 32], path: path.to_owned() }
}

fn sample_listing() -> TreeListing {
    let mut listing = TreeListing::default();
    // Inserted out of order: the digest sorts by path bytes.
    assert!(listing.insert(file("t3", 0o755, b"#!t3\n")));
    assert!(listing.insert(file("lib/b.node", 0o644, b"node")));
    assert!(listing.insert(dir("lib")));
    assert!(listing.insert(file("lib-a", 0o644, b"")));
    listing
}

#[test]
fn the_digest_hashes_sorted_d33_lines() {
    let lines = format!(
        "d 0555 0 - lib\nf 0444 0 {} lib-a\nf 0444 4 {} lib/b.node\nf 0555 5 {} t3\n",
        hex(&sha(b"")),
        hex(&sha(b"node")),
        hex(&sha(b"#!t3\n")),
    );
    let listing = sample_listing();
    assert_eq!(listing.digest(), hex(&sha(lines.as_bytes())));
    assert_eq!((listing.files(), listing.directories(), listing.bytes()), (3, 1, 9));
    assert_eq!(listing.file_sha256("t3"), Some(hex(&sha(b"#!t3\n"))));
    assert_eq!(listing.file_sha256("lib"), None);
}

#[test]
fn a_duplicate_path_is_not_listed_twice() {
    let mut listing = sample_listing();
    assert!(!listing.insert(file("t3", 0o755, b"other")));
    assert_eq!(listing.files(), 3);
}

/// Writes the sample tree with the installer's final modes.
fn write_sample(root: &Path) {
    fs::create_dir_all(root.join("lib")).unwrap();
    fs::write(root.join("t3"), b"#!t3\n").unwrap();
    fs::write(root.join("lib/b.node"), b"node").unwrap();
    fs::write(root.join("lib-a"), b"").unwrap();
    for (path, mode) in [("t3", 0o555), ("lib/b.node", 0o444), ("lib-a", 0o444)] {
        fs::set_permissions(root.join(path), fs::Permissions::from_mode(mode)).unwrap();
    }
}

fn sample_tree() -> ReleaseTree {
    let listing = sample_listing();
    ReleaseTree {
        root: "t3-test".to_owned(),
        files: listing.files(),
        directories: listing.directories(),
        bytes: listing.bytes(),
        digest: listing.digest(),
        executable: "t3".to_owned(),
        executable_sha256: listing.file_sha256("t3").unwrap(),
    }
}

/// Makes a test tree writable again so the temporary folder can be removed.
fn writable(root: &Path) {
    for path in ["t3", "lib/b.node", "lib-a"] {
        let _ = fs::set_permissions(root.join(path), fs::Permissions::from_mode(0o644));
    }
}

#[test]
fn an_untouched_installed_tree_passes() {
    let folder = tempfile::tempdir().unwrap();
    write_sample(folder.path());
    assert_eq!(verify_installed_tree(folder.path(), &sample_tree()), Ok(()));
    writable(folder.path());
}

#[test]
fn each_change_to_an_installed_tree_fails() {
    type Change = fn(&Path);
    let changes: [(&str, Change, MismatchKind); 6] = [
        ("extra file", |r| fs::write(r.join("lib/extra"), b"").unwrap(), MismatchKind::Count),
        ("removed file", |r| fs::remove_file(r.join("lib-a")).unwrap(), MismatchKind::Count),
        ("changed byte", |r| {
            writable(r);
            fs::write(r.join("lib/b.node"), b"nodf").unwrap();
        }, MismatchKind::Digest),
        ("changed t3", |r| {
            writable(r);
            fs::write(r.join("t3"), b"#!t4\n").unwrap();
        }, MismatchKind::Hash),
        ("chmod", |r| {
            fs::set_permissions(r.join("lib-a"), fs::Permissions::from_mode(0o555)).unwrap();
        }, MismatchKind::Digest),
        ("symlink", |r| {
            fs::remove_file(r.join("lib-a")).unwrap();
            symlink("t3", r.join("lib-a")).unwrap();
        }, MismatchKind::Type),
    ];
    for (name, change, kind) in changes {
        let folder = tempfile::tempdir().unwrap();
        write_sample(folder.path());
        change(folder.path());
        let found = verify_installed_tree(folder.path(), &sample_tree()).unwrap_err();
        assert_eq!(found.what, kind, "{name}");
        writable(folder.path());
    }
}

#[test]
fn a_missing_root_fails() {
    let folder = tempfile::tempdir().unwrap();
    let found = verify_installed_tree(&folder.path().join("absent"), &sample_tree()).unwrap_err();
    assert_eq!(found.what, MismatchKind::Missing);
}
