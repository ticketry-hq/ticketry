//! The installer end to end from a download: progress, launch check,
//! leftovers, free space, cancel and resume, one install at a time. The rig
//! is in `runtime_installer_rig.rs`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::Ordering;

use super::rig::*;
use super::*;
use crate::install_layout::space_needed;
use crate::installed_runtime_check::check_installation;

#[tokio::test]
async fn a_download_installs_a_read_only_recorded_tree() {
    let rig = Rig::new().await;
    rig.server.slow.store(true, Ordering::SeqCst);
    let (installer, recorder) = rig.installer();
    assert_eq!(installer.status(), Status::NotInstalled { partial_bytes: 0, complete: false });
    installer.install().unwrap();
    let seen = until(&installer, installed).await;
    let order = ["notInstalled", "downloading", "verifying", "unpacking", "installed"];
    let mut ranks: Vec<usize> = seen.iter().map(|s| order.iter().position(|o| *o == state(s)).unwrap()).collect();
    assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    ranks.dedup();
    assert!(ranks.contains(&1), "downloading was published: {seen:?}");
    let layout = rig.layout();
    let dir = layout.version_dir(&rig.pin.version);
    assert_eq!(check_installation(&layout, rig.pin), LaunchCheck::Installed(dir.clone()));
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir.join("t3")), mode(&dir.join("lib/data.bin")), mode(&dir)), (0o555, 0o444, 0o555));
    let RecordState::Current(record) = read_record(&layout, rig.pin) else { panic!("no record") };
    assert_eq!(record.source, InstallSource::Download);
    assert_eq!(fs::read_dir(layout.downloads()).unwrap().count(), 0, "the partial is gone");
    assert_eq!(recorder.events(), ["before_replace present=false", "after_installed recorded=true"]);
}

#[tokio::test]
async fn a_recorded_install_waits_for_the_launch_check() {
    let rig = Rig::new().await;
    let (installer, _) = rig.installer();
    installer.install().unwrap();
    until(&installer, installed).await;
    let (second, _) = rig.installer();
    assert_eq!(second.status(), Status::Checking);
    second.install().unwrap();
    second.set_launch_check(&LaunchCheck::Installed(rig.layout().version_dir("9.9.9")));
    assert_eq!(second.status(), Status::Installed { version: "9.9.9".into() });
    second.set_launch_check(&LaunchCheck::Damaged("late".into()));
    assert!(installed(&second.status()), "only checking is turned");
    let (third, _) = rig.installer();
    third.set_launch_check(&LaunchCheck::Damaged("changed".into()));
    assert_eq!(third.status(), Status::Damaged);
    let (fourth, _) = rig.installer();
    fourth.mark_damaged();
    assert_eq!(fourth.status(), Status::Damaged);
    assert_eq!(rig.server.ranges().len(), 1, "no download after the first");
}

#[tokio::test]
async fn crash_leftovers_are_collected_and_an_unrecorded_folder_replaced() {
    let rig = Rig::new().await;
    let layout = rig.layout();
    for dir in [layout.new_staging_dir(), layout.new_trash_dir(), layout.version_dir(&rig.pin.version)] {
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(dir.join("lib/stale"), "stale").unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    }
    let (installer, recorder) = rig.installer();
    let left: Vec<String> = fs::read_dir(layout.root()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(left, ["versions"], "staging and trash are collected at construction");
    assert_eq!(installer.status(), Status::NotInstalled { partial_bytes: 0, complete: false });
    installer.install().unwrap();
    until(&installer, installed).await;
    let dir = layout.version_dir(&rig.pin.version);
    assert!(!dir.join("lib/stale").exists());
    assert_eq!(check_installation(&layout, rig.pin), LaunchCheck::Installed(dir));
    assert_eq!(recorder.events()[0], "before_replace present=true");
}

#[tokio::test]
async fn too_little_space_fails_before_any_request() {
    let rig = Rig::new().await;
    let (installer, _) = rig.installer_with(rig.server.url(), tiny);
    installer.install().unwrap();
    let seen = until(&installer, |s| matches!(s, Status::Failed { .. })).await;
    let needed = space_needed(rig.pin, 0);
    assert_eq!(
        seen.last().unwrap(),
        &Status::Failed { reason: Reason::DiskFull, partial_bytes: 0, needed: Some(needed), available: Some(1000) }
    );
    assert!(rig.server.ranges().is_empty());
}

#[tokio::test]
async fn cancel_keeps_the_partial_and_install_resumes_it() {
    let rig = Rig::new().await;
    rig.server.slow.store(true, Ordering::SeqCst);
    let (installer, _) = rig.installer();
    installer.install().unwrap();
    until(&installer, |s| matches!(s, Status::Downloading { received, .. } if *received > 16 * 1024)).await;
    installer.cancel().await;
    let Status::NotInstalled { partial_bytes, complete: false } = installer.status() else {
        panic!("{:?}", installer.status())
    };
    assert!(partial_bytes > 0);
    rig.server.slow.store(false, Ordering::SeqCst);
    installer.install().unwrap();
    until(&installer, installed).await;
    assert_eq!(rig.server.ranges(), [None, Some(partial_bytes)]);
}

#[tokio::test]
async fn a_complete_partial_finishes_with_no_request() {
    let rig = Rig::new().await;
    let downloads = rig.layout().downloads();
    fs::create_dir_all(&downloads).unwrap();
    let paths = PartialPaths::new(&downloads, &rig.pin.asset);
    fs::copy(&rig.archive, &paths.partial).unwrap();
    paths.write_record(&rig.pin.asset, rig.pin.asset.bytes).unwrap();
    let closed = Url::parse("http://127.0.0.1:9/asset.tar.gz").unwrap();
    let (installer, _) = rig.installer_with(closed, plenty);
    assert_eq!(installer.status(), Status::NotInstalled { partial_bytes: rig.pin.asset.bytes, complete: true });
    installer.install().unwrap();
    until(&installer, installed).await;
    assert!(rig.server.ranges().is_empty());
}

#[tokio::test]
async fn one_install_runs_at_a_time() {
    let rig = Rig::new().await;
    rig.server.slow.store(true, Ordering::SeqCst);
    let (installer, _) = rig.installer();
    installer.install().unwrap();
    installer.install().unwrap();
    assert_eq!(installer.reinstall(), Err(InstallRefusal::Busy));
    assert_eq!(installer.install_from_file(rig.archive.clone()), Err(InstallRefusal::Busy));
    until(&installer, installed).await;
    assert_eq!(rig.server.ranges(), [None], "one download");
}

#[tokio::test]
async fn progress_goes_out_at_most_four_times_a_second() {
    let rig = Rig::new().await;
    let (installer, _) = rig.installer();
    let mut status = installer.subscribe();
    status.mark_unchanged();
    let start = Instant::now();
    let mut sent = 0;
    for event in 0..100u64 {
        let at = start + Duration::from_millis(event * 10);
        installer.progress_at(Status::Downloading { received: event, total: 100, attempt: 1 }, at);
        if status.has_changed().unwrap() {
            status.mark_unchanged();
            sent += 1;
        }
    }
    assert!((1..=4).contains(&sent), "{sent} progress updates in 1 s");
}
