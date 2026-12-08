//! The D-36 entry policy, proved on small archives built in each test.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;
use sha2::{Digest, Sha256};
use tar::{EntryType, Header};

use super::*;
use crate::tree_digest::{list_installed_tree, verify_installed_tree};

const ROOT: &str = "t3-9.9.9-test";

/// One entry of a fixture archive.
#[derive(Clone)]
struct Item {
    name: Vec<u8>,
    kind: EntryType,
    mode: u32,
    data: Vec<u8>,
    gnu: bool,
}

fn folder(path: &str) -> Item {
    Item { name: format!("{ROOT}/{path}").into_bytes(), kind: EntryType::Directory, mode: 0o755, data: vec![], gnu: false }
}

fn file(path: &str, mode: u32, data: &[u8]) -> Item {
    Item { name: format!("{ROOT}/{path}").into_bytes(), kind: EntryType::Regular, mode, data: data.to_vec(), gnu: false }
}

fn raw(name: &str, kind: EntryType) -> Item {
    Item { name: name.as_bytes().to_vec(), kind, mode: 0o644, data: vec![], gnu: false }
}

fn long_name() -> String {
    format!("{}/{}", "node_modules/@scope/package-with-a-long-name/dist", "x".repeat(70))
}

/// The accepted fixture: a root, folders, t3, and long paths in both encodings.
fn good_items() -> Vec<Item> {
    let mut gnu = file(&format!("{}.gnu", long_name()), 0o644, b"gnu long name");
    gnu.gnu = true;
    vec![
        Item { name: format!("{ROOT}/").into_bytes(), ..folder("") },
        folder("lib"),
        folder("node_modules"),
        folder("node_modules/@scope"),
        folder("node_modules/@scope/package-with-a-long-name"),
        folder("node_modules/@scope/package-with-a-long-name/dist"),
        file("t3", 0o755, b"#!/bin/sh\necho t3\n"),
        file("lib/a.node", 0o644, b"native module"),
        file("lib/empty", 0o644, b""),
        file(&long_name(), 0o644, b"ustar prefix"),
        gnu,
    ]
}

fn header_for(item: &Item) -> Header {
    let mut header = if item.gnu { Header::new_gnu() } else { Header::new_ustar() };
    header.set_entry_type(item.kind);
    header.set_mode(item.mode);
    header.set_size(item.data.len() as u64);
    header
}

/// Writes the items as a .tar.gz. Short names go straight into the header
/// so that paths the tar crate would refuse to build can still be tested.
fn archive(folder: &Path, items: &[Item]) -> PathBuf {
    let path = folder.join("fixture.tar.gz");
    let mut builder = tar::Builder::new(GzEncoder::new(fs::File::create(&path).unwrap(), Compression::fast()));
    for item in items {
        let mut header = header_for(item);
        if item.name.len() <= 100 {
            header.as_old_mut().name[..item.name.len()].copy_from_slice(&item.name);
            header.set_cksum();
            builder.append(&header, item.data.as_slice()).unwrap();
        } else if item.gnu {
            let name = String::from_utf8(item.name.clone()).unwrap();
            builder.append_data(&mut header, name, item.data.as_slice()).unwrap();
        } else {
            header.set_path(String::from_utf8(item.name.clone()).unwrap()).unwrap();
            header.set_cksum();
            builder.append(&header, item.data.as_slice()).unwrap();
        }
    }
    builder.into_inner().unwrap().finish().unwrap().flush().unwrap();
    path
}

/// The pinned tree a fixture would have if every item were admitted.
fn tree_of(items: &[Item]) -> ReleaseTree {
    let mut listing = TreeListing::default();
    for item in items {
        let name = String::from_utf8(item.name.clone()).unwrap();
        let path = name.trim_end_matches('/').trim_start_matches(&format!("{ROOT}/")).to_owned();
        if path == ROOT || path.is_empty() {
            continue;
        }
        let kind = if item.kind == EntryType::Directory { EntryKind::Dir } else { EntryKind::File };
        let sha256 = Sha256::digest(&item.data).into();
        listing.insert(TreeEntry { kind, mode: item.mode, size: item.data.len() as u64, sha256, path });
    }
    ReleaseTree {
        root: ROOT.to_owned(),
        files: listing.files(),
        directories: listing.directories(),
        bytes: listing.bytes(),
        digest: listing.digest(),
        executable: "t3".to_owned(),
        executable_sha256: listing.file_sha256("t3").unwrap_or_default(),
    }
}

fn verified(path: &Path) -> VerifiedArchive {
    let sha = hex(&hash_file(path).unwrap());
    VerifiedArchive::check(path, fs::metadata(path).unwrap().len(), &sha).unwrap()
}

fn unpack(items: &[Item], tree: &ReleaseTree) -> (tempfile::TempDir, Result<TreeListing, UnpackRefusal>) {
    let folder = tempfile::tempdir().unwrap();
    let path = archive(folder.path(), items);
    let staging = folder.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let result = unpack_verified_archive(&verified(&path), &staging, tree, |_| {});
    (folder, result)
}

#[test]
fn the_accepted_archive_unpacks_read_only_and_matches_its_pin() {
    let items = good_items();
    let tree = tree_of(&items);
    let (folder, result) = unpack(&items, &tree);
    let listing = result.unwrap();
    let staging = folder.path().join("staging");
    assert_eq!(listing.digest(), tree.digest);
    assert_eq!(verify_installed_tree(&staging, &tree), Ok(()));
    assert_eq!(list_installed_tree(&staging).unwrap().digest(), tree.digest);
    let mode = |p: &str| fs::metadata(staging.join(p)).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode("t3"), mode("lib/a.node"), mode("lib")), (0o555, 0o444, 0o555));
    assert_eq!(fs::read(staging.join(long_name())).unwrap(), b"ustar prefix");
    assert_eq!(fs::read(staging.join(format!("{}.gnu", long_name()))).unwrap(), b"gnu long name");
    remove_tree(&staging).unwrap();
    assert!(!staging.exists());
}

#[test]
fn progress_counts_every_file() {
    let items = good_items();
    let tree = tree_of(&items);
    let folder = tempfile::tempdir().unwrap();
    let path = archive(folder.path(), &items);
    let staging = folder.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let mut seen = Vec::new();
    let listing = unpack_verified_archive(&verified(&path), &staging, &tree, |p| seen.push(p)).unwrap();
    assert_eq!(listing.digest(), tree.digest);
    assert_eq!(seen.last(), Some(&UnpackProgress { files: tree.files, total_files: tree.files }));
}

/// A folder stored as 0700, and a file whose folder has no entry: the pin
/// the inspector makes must be the tree the launch check later reads.
#[test]
fn the_inspected_pin_is_what_the_launch_check_reads() {
    let mut private = folder("private");
    private.mode = 0o700;
    let mut items = good_items();
    items.push(private);
    items.push(file("private/key", 0o600, b"k"));
    items.push(file("implicit/nested/data", 0o644, b"no folder entries"));
    let folder = tempfile::tempdir().unwrap();
    let path = archive(folder.path(), &items);
    let (_, _, listing) = inspect_release_archive(&path, ROOT).unwrap();
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1, "the inspection folder is gone");
    let tree = ReleaseTree {
        files: listing.files(),
        directories: listing.directories(),
        bytes: listing.bytes(),
        digest: listing.digest(),
        executable_sha256: listing.file_sha256("t3").unwrap(),
        ..tree_of(&items)
    };
    let staging = folder.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let unpacked = unpack_verified_archive(&verified(&path), &staging, &tree, |_| {}).unwrap();
    assert_eq!(unpacked, list_installed_tree(&staging).unwrap());
    assert_eq!(verify_installed_tree(&staging, &tree), Ok(()));
    let mode = |p: &str| fs::metadata(staging.join(p)).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode("private"), mode("implicit"), mode("implicit/nested")), (0o555, 0o555, 0o555));
}

#[test]
fn a_changed_archive_is_not_verified() {
    let folder = tempfile::tempdir().unwrap();
    let path = archive(folder.path(), &good_items());
    let size = fs::metadata(&path).unwrap().len();
    let sha = hex(&hash_file(&path).unwrap());
    let mut bytes = fs::read(&path).unwrap();
    bytes[20] ^= 1;
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(VerifiedArchive::check(&path, size, &sha), Err(ArchiveCheck::Checksum)));
    assert!(matches!(VerifiedArchive::check(&path, size + 1, &sha), Err(ArchiveCheck::Size)));
}

fn assert_refused(extra: Item, expect_mismatch: bool, name: &str) {
    let good = good_items();
    let tree = tree_of(&good);
    let mut items = good;
    items.push(extra);
    let (_folder, result) = unpack(&items, &tree);
    match result {
        Err(UnpackRefusal::Refused { .. }) if !expect_mismatch => {}
        Err(UnpackRefusal::TreeMismatch) if expect_mismatch => {}
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn each_policy_breach_is_refused() {
    let mut symlink = raw(&format!("{ROOT}/lib/link"), EntryType::Symlink);
    symlink.mode = 0o755;
    let cases: Vec<(&str, Item)> = vec![
        ("symlink", symlink),
        ("hard link", raw(&format!("{ROOT}/lib/hard"), EntryType::Link)),
        ("device", raw(&format!("{ROOT}/lib/dev"), EntryType::Char)),
        ("fifo", raw(&format!("{ROOT}/lib/fifo"), EntryType::Fifo)),
        ("absolute path", raw(&format!("/{ROOT}/lib/abs"), EntryType::Regular)),
        ("dot-dot", raw(&format!("{ROOT}/lib/../escape"), EntryType::Regular)),
        ("dot", raw(&format!("{ROOT}/./lib/x"), EntryType::Regular)),
        ("other root", raw("t3-other/lib/x", EntryType::Regular)),
        ("AppleDouble", raw(&format!("{ROOT}/lib/._a.node"), EntryType::Regular)),
        ("duplicate file", file("lib/a.node", 0o644, b"native module")),
        ("duplicate folder", folder("lib")),
        ("oversized path", Item { gnu: true, ..file(&format!("{}f", "p/".repeat(520)), 0o644, b"") }),
    ];
    for (name, item) in cases {
        assert_refused(item, false, name);
    }
}

#[test]
fn an_extra_file_or_a_different_tree_is_a_mismatch() {
    assert_refused(file("lib/extra", 0o644, b"x"), true, "extra file");
    let good = good_items();
    let mut tree = tree_of(&good);
    tree.digest = "0".repeat(64);
    let (_folder, result) = unpack(&good, &tree);
    assert!(matches!(result, Err(UnpackRefusal::TreeMismatch)));
}

#[test]
fn a_file_longer_than_its_header_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let items = good_items();
    let tree = tree_of(&items);
    let path = folder.path().join("short-header.tar.gz");
    let mut builder = tar::Builder::new(GzEncoder::new(fs::File::create(&path).unwrap(), Compression::fast()));
    for item in &items[..7] {
        let mut header = header_for(item);
        header.as_old_mut().name[..item.name.len()].copy_from_slice(&item.name);
        header.set_cksum();
        builder.append(&header, item.data.as_slice()).unwrap();
    }
    // A header that claims 4 bytes followed by a full 512-byte block of data:
    // the extra bytes land where the next header should be.
    let mut header = Header::new_ustar();
    header.set_path(format!("{ROOT}/lib/short")).unwrap();
    header.set_size(4);
    header.set_mode(0o644);
    header.set_cksum();
    builder.get_mut().write_all(header.as_bytes()).unwrap();
    builder.get_mut().write_all(&[b'x'; 1024]).unwrap();
    builder.into_inner().unwrap().finish().unwrap();
    let staging = folder.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let result = unpack_verified_archive(&verified(&path), &staging, &tree, |_| {});
    assert!(matches!(result, Err(UnpackRefusal::Refused { .. })), "{result:?}");
}

/// The real pinned archive, when `TICKETRY_T3_PINNED_ARCHIVE` names a copy:
/// its listing must equal config/t3-pin.json (D-33's format check).
#[test]
#[ignore = "needs a local copy of the pinned release archive"]
fn the_pinned_archive_matches_the_pin_file() {
    let path = PathBuf::from(std::env::var_os("TICKETRY_T3_PINNED_ARCHIVE").expect("set TICKETRY_T3_PINNED_ARCHIVE"));
    let pin = crate::release_pin::t3_release_pin();
    let archive = VerifiedArchive::check(&path, pin.asset.bytes, &pin.asset.sha256).unwrap();
    let staging = tempfile::tempdir().unwrap();
    let listing = unpack_verified_archive(&archive, staging.path(), &pin.tree, |_| {}).unwrap();
    remove_tree(staging.path()).unwrap();
    assert_eq!(listing.digest(), pin.tree.digest);
    assert_eq!((listing.files(), listing.directories(), listing.bytes()), (pin.tree.files, pin.tree.directories, pin.tree.bytes));
}

#[test]
fn inspection_reports_the_facts_a_pin_needs_and_refuses_a_breach() {
    let items = good_items();
    let tree = tree_of(&items);
    let folder = tempfile::tempdir().unwrap();
    let path = archive(folder.path(), &items);
    let (bytes, sha256, listing) = inspect_release_archive(&path, ROOT).unwrap();
    assert_eq!(bytes, fs::metadata(&path).unwrap().len());
    assert_eq!(sha256, hex(&hash_file(&path).unwrap()));
    assert_eq!((listing.digest(), listing.files(), listing.bytes()), (tree.digest.clone(), tree.files, tree.bytes));
    assert_eq!(listing.file_sha256("t3"), Some(tree.executable_sha256));
    assert!(inspect_release_archive(&path, "t3-other").is_err());
    let mut breach = good_items();
    breach.push(raw(&format!("{ROOT}/lib/link"), EntryType::Symlink));
    let other = folder.path().join("breach");
    fs::create_dir(&other).unwrap();
    let path = archive(&other, &breach);
    assert!(inspect_release_archive(&path, ROOT).is_err());
}
