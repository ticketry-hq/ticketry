//! The installer end to end, over a loopback server and a fixture archive
//! whose pin is computed with the installer's own inspector. Supervision is a
//! recording fake; no real T3 runs.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, Ordering};

use flate2::write::GzEncoder;
use flate2::Compression;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::archive_unpack::inspect_release_archive;
use crate::install_layout::{space_needed, RuntimeLayout};
use crate::installed_runtime_check::check_installation;

const LIMIT: Duration = Duration::from_secs(20);
const ROOT: &str = "t3-9.9.9-test";

/// A `.tar.gz` with a root, `t3`, and a 256 KiB file, and the pin that describes it.
fn fixture(folder: &Path) -> (PathBuf, &'static T3ReleasePin) {
    let path = folder.join("t3-9.9.9-test.tar.gz");
    let mut builder = tar::Builder::new(GzEncoder::new(fs::File::create(&path).unwrap(), Compression::fast()));
    let mut add = |name: &str, mode: u32, data: &[u8], folder: bool| {
        let mut header = tar::Header::new_ustar();
        header.set_entry_type(if folder { tar::EntryType::Directory } else { tar::EntryType::Regular });
        header.set_mode(mode);
        header.set_size(data.len() as u64);
        builder.append_data(&mut header, name, data).unwrap();
    };
    let mut seed = 7u32;
    let noise: Vec<u8> = (0..256 * 1024)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8
        })
        .collect();
    add(&format!("{ROOT}/"), 0o755, b"", true);
    add(&format!("{ROOT}/t3"), 0o755, b"#!/bin/sh\necho t3\n", false);
    add(&format!("{ROOT}/lib/"), 0o755, b"", true);
    add(&format!("{ROOT}/lib/data.bin"), 0o644, &noise, false);
    builder.into_inner().unwrap().finish().unwrap();
    let (bytes, sha256, listing) = inspect_release_archive(&path, ROOT).unwrap();
    let mut pin = t3_release_pin().clone();
    pin.version = "9.9.9".into();
    pin.asset.name = "t3-9.9.9-test.tar.gz".into();
    pin.asset.url = format!("https://example.invalid/{}", pin.asset.name);
    (pin.asset.bytes, pin.asset.sha256) = (bytes, sha256);
    pin.tree.root = ROOT.into();
    pin.tree.files = listing.files();
    pin.tree.directories = listing.directories();
    pin.tree.bytes = listing.bytes();
    pin.tree.digest = listing.digest();
    pin.tree.executable_sha256 = listing.file_sha256("t3").unwrap();
    (path, Box::leak(Box::new(pin)))
}

/// Serves one body with Range support; slow sends 4 KiB every 10 ms.
#[derive(Clone)]
struct Server {
    port: u16,
    body: Arc<Vec<u8>>,
    slow: Arc<AtomicBool>,
    ranges: Arc<Mutex<Vec<Option<u64>>>>,
}

impl Server {
    async fn start(body: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Self {
            port: listener.local_addr().unwrap().port(),
            body: Arc::new(body),
            slow: Arc::default(),
            ranges: Arc::default(),
        };
        let served = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(served.clone().serve(stream));
            }
        });
        server
    }

    fn url(&self) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}/asset.tar.gz", self.port)).unwrap()
    }

    fn ranges(&self) -> Vec<Option<u64>> {
        self.ranges.lock().unwrap().clone()
    }

    async fn serve(self, mut stream: TcpStream) {
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).await.unwrap_or(0) == 1 {
            request.push(byte[0]);
        }
        let text = String::from_utf8_lossy(&request).to_lowercase();
        let start = text
            .lines()
            .find_map(|l| l.strip_prefix("range: bytes="))
            .map(|r| r.trim_end_matches('-').parse::<u64>().unwrap());
        self.ranges.lock().unwrap().push(start);
        let total = self.body.len();
        let from = start.unwrap_or(0) as usize;
        let head = match start {
            Some(_) => format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{total}\r\nConnection: close\r\n\r\n",
                total - from,
                total - 1
            ),
            None => format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"),
        };
        if stream.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        for chunk in self.body[from..].chunks(4096) {
            if stream.write_all(chunk).await.is_err() {
                return;
            }
            if self.slow.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    }
}

/// Records each call with what `versions/` held at that moment.
struct Recorder {
    layout: RuntimeLayout,
    version: String,
    events: Mutex<Vec<String>>,
}

impl Recorder {
    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

impl InstallSupervision for Recorder {
    fn before_replace(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let present = self.layout.version_dir(&self.version).exists();
            self.events.lock().unwrap().push(format!("before_replace present={present}"));
        })
    }

    fn after_installed(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let recorded = self.layout.record_path(&self.version).exists();
            self.events.lock().unwrap().push(format!("after_installed recorded={recorded}"));
        })
    }
}

fn plenty(_: &Path) -> io::Result<u64> {
    Ok(u64::MAX)
}

fn tiny(_: &Path) -> io::Result<u64> {
    Ok(1000)
}

struct Rig {
    _folder: tempfile::TempDir,
    data: PathBuf,
    archive: PathBuf,
    pin: &'static T3ReleasePin,
    server: Server,
}

impl Rig {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (archive, pin) = fixture(folder.path());
        let server = Server::start(fs::read(&archive).unwrap()).await;
        let data = folder.path().join("data");
        fs::create_dir(&data).unwrap();
        Self { _folder: folder, data, archive, pin, server }
    }

    fn layout(&self) -> RuntimeLayout {
        RuntimeLayout::for_data_dir(&self.data)
    }

    fn installer_with(&self, url: Url, free_space: fn(&Path) -> io::Result<u64>) -> (Arc<ChatHostInstaller>, Arc<Recorder>) {
        let recorder = Arc::new(Recorder { layout: self.layout(), version: self.pin.version.clone(), events: Mutex::default() });
        let mut download = DownloadConfig::new("test");
        download.environment_proxies = false;
        download.retry_waits = [Duration::from_millis(10); 3];
        download.sync_every = 8 * 1024;
        let parts = InstallerParts { layout: self.layout(), pin: self.pin, url, download, free_space };
        (ChatHostInstaller::with_parts(parts, recorder.clone()), recorder)
    }

    fn installer(&self) -> (Arc<ChatHostInstaller>, Arc<Recorder>) {
        self.installer_with(self.server.url(), plenty)
    }
}

/// Waits for a status matching `wanted` and returns every status seen.
async fn until(installer: &ChatHostInstaller, wanted: impl Fn(&Status) -> bool) -> Vec<Status> {
    let mut statuses = installer.subscribe();
    let mut seen = vec![statuses.borrow_and_update().clone()];
    let reached = tokio::time::timeout(LIMIT, async {
        while !wanted(seen.last().unwrap()) {
            statuses.changed().await.unwrap();
            seen.push(statuses.borrow_and_update().clone());
        }
    })
    .await;
    assert!(reached.is_ok(), "never reached; saw {seen:?}");
    seen
}

fn installed(status: &Status) -> bool {
    matches!(status, Status::Installed { .. })
}

fn state(status: &Status) -> &'static str {
    match status {
        Status::NotInstalled { .. } => "notInstalled",
        Status::Downloading { .. } => "downloading",
        Status::Verifying => "verifying",
        Status::Unpacking { .. } => "unpacking",
        Status::Installed { .. } => "installed",
        _ => "other",
    }
}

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
