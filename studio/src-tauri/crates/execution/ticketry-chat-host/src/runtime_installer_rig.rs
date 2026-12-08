//! The installer tests' rig: a loopback server, a fixture archive whose pin
//! is computed with the installer's own inspector, and a recording fake for
//! supervision. No real T3 runs.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use flate2::write::GzEncoder;
use flate2::Compression;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::archive_unpack::inspect_release_archive;
use crate::install_layout::RuntimeLayout;

pub(super) const LIMIT: Duration = Duration::from_secs(20);
const ROOT: &str = "t3-9.9.9-test";

/// A `.tar.gz` with a root, `t3`, and a 256 KiB file, and the pin that describes it.
pub(super) fn fixture(folder: &Path) -> (PathBuf, &'static T3ReleasePin) {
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
pub(super) struct Server {
    port: u16,
    body: Arc<Vec<u8>>,
    pub(super) slow: Arc<AtomicBool>,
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

    pub(super) fn url(&self) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}/asset.tar.gz", self.port)).unwrap()
    }

    pub(super) fn ranges(&self) -> Vec<Option<u64>> {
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
pub(super) struct Recorder {
    layout: RuntimeLayout,
    version: String,
    events: Mutex<Vec<String>>,
}

impl Recorder {
    pub(super) fn events(&self) -> Vec<String> {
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

    fn after_failed(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.events.lock().unwrap().push("after_failed".to_owned());
        })
    }
}

pub(super) fn plenty(_: &Path) -> io::Result<u64> {
    Ok(u64::MAX)
}

pub(super) fn tiny(_: &Path) -> io::Result<u64> {
    Ok(1000)
}

pub(super) struct Rig {
    _folder: tempfile::TempDir,
    pub(super) data: PathBuf,
    pub(super) archive: PathBuf,
    pub(super) pin: &'static T3ReleasePin,
    pub(super) server: Server,
}

impl Rig {
    pub(super) async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (archive, pin) = fixture(folder.path());
        let server = Server::start(fs::read(&archive).unwrap()).await;
        let data = folder.path().join("data");
        fs::create_dir(&data).unwrap();
        Self { _folder: folder, data, archive, pin, server }
    }

    pub(super) fn layout(&self) -> RuntimeLayout {
        RuntimeLayout::for_data_dir(&self.data)
    }

    pub(super) fn installer_with(&self, url: Url, free_space: fn(&Path) -> io::Result<u64>) -> (Arc<ChatHostInstaller>, Arc<Recorder>) {
        let recorder = Arc::new(Recorder { layout: self.layout(), version: self.pin.version.clone(), events: Mutex::default() });
        let mut download = DownloadConfig::new("test");
        download.environment_proxies = false;
        download.retry_waits = [Duration::from_millis(10); 3];
        download.sync_every = 8 * 1024;
        let parts = InstallerParts { layout: self.layout(), pin: self.pin, url, download, free_space };
        (ChatHostInstaller::with_parts(parts, recorder.clone()), recorder)
    }

    pub(super) fn installer(&self) -> (Arc<ChatHostInstaller>, Arc<Recorder>) {
        self.installer_with(self.server.url(), plenty)
    }
}

/// Waits for a status matching `wanted` and returns every status seen.
pub(super) async fn until(installer: &ChatHostInstaller, wanted: impl Fn(&Status) -> bool) -> Vec<Status> {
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

pub(super) fn installed(status: &Status) -> bool {
    matches!(status, Status::Installed { .. })
}

pub(super) fn state(status: &Status) -> &'static str {
    match status {
        Status::NotInstalled { .. } => "notInstalled",
        Status::Downloading { .. } => "downloading",
        Status::Verifying => "verifying",
        Status::Unpacking { .. } => "unpacking",
        Status::Installed { .. } => "installed",
        _ => "other",
    }
}
