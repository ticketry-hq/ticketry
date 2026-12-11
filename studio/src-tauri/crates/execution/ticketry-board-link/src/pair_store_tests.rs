use super::*;

#[test]
fn retries_preserve_private_keys_and_the_original_t3_environment() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    assert!(load(root, "a", "b", "peer-t3").unwrap().is_none());
    assert!(crate::EstablishedPair::peer_environment(root, "a", "b")
        .unwrap()
        .is_none());
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    assert!(store(root, "a", "b", "peer-t3", &[8; 32]).is_err());
    assert!(store(root, "a", "b", "other-t3", &[7; 32]).is_err());
    assert!(load(root, "a", "b", "other-t3").is_err());
    assert!(load(root, "c", "b", "peer-t3").unwrap().is_none());
    assert_eq!(
        load(root, "a", "b", "peer-t3").unwrap().as_deref(),
        Some(&[7; 32])
    );
    assert_eq!(
        crate::EstablishedPair::peer_environment(root, "a", "b")
            .unwrap()
            .as_deref(),
        Some("peer-t3")
    );
    assert!(peer_environment(root, "b", "a").unwrap().is_none());
    let (file, _) = location(root, "a", "b").unwrap();
    assert_eq!(
        fs::metadata(file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let pair_dir = root.join("chat-host/board-pairs");
    assert_eq!(
        fs::metadata(&pair_dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(fs::read_dir(pair_dir).unwrap().count(), 1);
}

#[test]
fn refuses_a_nonprivate_or_renamed_key() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    let (original, _) = location(root, "a", "b").unwrap();
    let (other, _) = location(root, "a", "c").unwrap();
    let pair_dir = original.parent().unwrap();
    fs::set_permissions(pair_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(load(root, "a", "b", "peer-t3").is_err());
    assert!(peer_environment(root, "a", "b").is_err());
    fs::set_permissions(pair_dir, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(load(root, "a", "b", "peer-t3").is_err());
    assert!(peer_environment(root, "a", "b").is_err());
    fs::set_permissions(&original, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(original, other).unwrap();
    assert!(load(root, "a", "c", "peer-t3").is_err());
    assert!(peer_environment(root, "a", "c").is_err());
}

#[test]
fn lookup_rejects_invalid_or_inconsistent_environment_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    let (file, _) = location(root, "a", "b").unwrap();

    for (environment, error_kind) in [
        (b"peer_T3".as_slice(), ErrorKind::PermissionDenied),
        (b"peer/t3".as_slice(), ErrorKind::InvalidData),
        (&[b'a'; MAX_ID_BYTES + 1], ErrorKind::InvalidData),
    ] {
        let mut record = fs::read(&file).unwrap();
        record.truncate(KEY_RECORD_BYTES as usize);
        record.extend_from_slice(environment);
        fs::write(&file, record).unwrap();
        assert_eq!(
            peer_environment(root, "a", "b").unwrap_err().kind(),
            error_kind
        );
        assert!(load(root, "a", "b", "peer-t3").is_err());
    }
    assert_eq!(
        peer_environment(root, "a", "../b").unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn legacy_keys_require_the_original_environment_and_do_not_discover_it() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    let (file, _) = location(root, "a", "b").unwrap();
    let key_file = OpenOptions::new().write(true).open(file).unwrap();
    key_file.set_len(KEY_RECORD_BYTES).unwrap();

    assert!(peer_environment(root, "a", "b").unwrap().is_none());
    assert_eq!(
        load(root, "a", "b", "peer-t3").unwrap().as_deref(),
        Some(&[7; 32])
    );
    assert!(load(root, "a", "b", "other-t3").is_err());
    assert!(store(root, "a", "b", "other-t3", &[7; 32]).is_err());
    assert!(store(root, "a", "b", "peer-t3", &[8; 32]).is_err());
    store(root, "a", "b", "peer-t3", &[7; 32]).unwrap();
    assert_eq!(key_file.metadata().unwrap().len(), KEY_RECORD_BYTES);
}
