//! The installer from a chosen file and over an existing install: a file is
//! verified before anything installed is held or deleted (D-42), a reinstall
//! holds before deleting (D-37).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::rig::*;
use super::*;

#[tokio::test]
async fn a_chosen_file_installs_and_a_wrong_one_fails_leaving_the_partial() {
    let rig = Rig::new().await;
    let downloads = rig.layout().downloads();
    fs::create_dir_all(&downloads).unwrap();
    let paths = PartialPaths::new(&downloads, &rig.pin.asset);
    let half = &fs::read(&rig.archive).unwrap()[..1000];
    fs::write(&paths.partial, half).unwrap();
    paths.write_record(&rig.pin.asset, 1000).unwrap();
    let wrong = rig.data.join("wrong.tar.gz");
    fs::write(&wrong, b"not the archive").unwrap();
    let (installer, _) = rig.installer();
    installer.install_from_file(wrong.clone()).unwrap();
    let seen = until(&installer, |s| matches!(s, Status::Failed { .. })).await;
    assert!(matches!(seen.last().unwrap(), Status::Failed { reason: Reason::WrongFile, partial_bytes: 1000, .. }));
    assert!(!rig.layout().import_path(&rig.pin.asset).exists());
    let before = fs::read(&rig.archive).unwrap();
    installer.install_from_file(rig.archive.clone()).unwrap();
    until(&installer, installed).await;
    assert_eq!(fs::read(&rig.archive).unwrap(), before, "the chosen file is unchanged");
    assert_eq!(fs::read(&paths.partial).unwrap(), half, "the paused partial survives both");
    let RecordState::Current(record) = read_record(&rig.layout(), rig.pin) else { panic!("no record") };
    assert_eq!(record.source, InstallSource::File);
    assert!(rig.server.ranges().is_empty());
}

#[tokio::test]
async fn reinstall_holds_before_deleting_and_install_on_damaged_reinstalls() {
    let rig = Rig::new().await;
    let (installer, recorder) = rig.installer();
    installer.install().unwrap();
    until(&installer, installed).await;
    installer.reinstall().unwrap();
    assert!(crate::test_support::eventually(LIMIT, || recorder.events().len() == 4).await);
    assert!(installed(&installer.status()));
    installer.mark_damaged();
    assert_eq!(installer.status(), Status::Damaged);
    installer.install().unwrap();
    assert!(crate::test_support::eventually(LIMIT, || recorder.events().len() == 6).await);
    assert!(installed(&installer.status()));
    let events = recorder.events();
    assert_eq!(
        events,
        [
            "before_replace present=false",
            "after_installed recorded=true",
            "before_replace present=true",
            "after_installed recorded=true",
            "before_replace present=true",
            "after_installed recorded=true",
        ]
    );
    assert_eq!(rig.server.ranges().len(), 3);
}

/// An installed release whose record and tree are both in place.
fn assert_install_kept(rig: &Rig) {
    let layout = rig.layout();
    assert!(matches!(read_record(&layout, rig.pin), RecordState::Current(_)), "the record is kept");
    let dir = layout.version_dir(&rig.pin.version);
    assert!(dir.join("t3").is_file(), "the tree is kept");
}

#[tokio::test]
async fn a_wrong_file_on_an_installed_runtime_changes_nothing() {
    let rig = Rig::new().await;
    let (installer, recorder) = rig.installer();
    installer.install().unwrap();
    until(&installer, installed).await;
    let wrong = rig.data.join("wrong.tar.gz");
    fs::write(&wrong, b"not the archive").unwrap();
    installer.install_from_file(wrong).unwrap();
    installer.cancel().await;
    assert!(installed(&installer.status()), "{:?}", installer.status());
    assert_install_kept(&rig);
    assert_eq!(recorder.events(), ["before_replace present=false", "after_installed recorded=true"]);
}

#[tokio::test]
async fn a_wrong_file_on_a_damaged_runtime_holds_nothing_and_deletes_nothing() {
    let rig = Rig::new().await;
    let (installer, recorder) = rig.installer();
    installer.install().unwrap();
    until(&installer, installed).await;
    installer.mark_damaged();
    let wrong = rig.data.join("wrong.tar.gz");
    fs::write(&wrong, b"not the archive").unwrap();
    installer.install_from_file(wrong).unwrap();
    let seen = until(&installer, |s| matches!(s, Status::Failed { .. })).await;
    assert!(matches!(seen.last().unwrap(), Status::Failed { reason: Reason::WrongFile, .. }));
    assert_install_kept(&rig);
    assert_eq!(
        recorder.events(),
        ["before_replace present=false", "after_installed recorded=true"],
        "no hold is taken for a file that was never verified"
    );
}

#[tokio::test]
async fn a_failed_replace_releases_the_hold_the_file_install_took() {
    let rig = Rig::new().await;
    let (installer, recorder) = rig.installer();
    installer.install().unwrap();
    until(&installer, installed).await;
    installer.mark_damaged();
    let versions = rig.layout().versions();
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();
    installer.install_from_file(rig.archive.clone()).unwrap();
    until(&installer, |s| matches!(s, Status::Failed { .. })).await;
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    assert_install_kept(&rig);
    assert_eq!(
        recorder.events(),
        [
            "before_replace present=false",
            "after_installed recorded=true",
            "before_replace present=true",
            "after_failed",
        ]
    );
}
