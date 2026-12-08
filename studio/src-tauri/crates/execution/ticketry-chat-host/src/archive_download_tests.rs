//! D-35 against a loopback HTTP fake that misbehaves on demand.

use std::collections::VecDeque;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::archive_import::{import_archive_file, import_path};
use crate::tree_digest::hex;

const SIZE: usize = 10_000;

fn body() -> Vec<u8> {
    (0..SIZE).map(|i| (i * 7 % 251) as u8).collect()
}

fn asset() -> ReleaseAsset {
    ReleaseAsset {
        name: "t3-test.tar.gz".to_owned(),
        url: "https://example.invalid/t3-test.tar.gz".to_owned(),
        bytes: SIZE as u64,
        sha256: hex(&Sha256::digest(body()).into()),
    }
}

fn config() -> DownloadConfig {
    DownloadConfig {
        connect_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_millis(300),
        retry_waits: [Duration::from_millis(10); 3],
        sync_every: 1024,
        user_agent: "Ticketry/test".to_owned(),
        environment_proxies: false,
    }
}

/// What the fake does with the next request.
#[derive(Clone, Debug)]
enum Reply {
    /// Honours Range with 206, or sends the whole body with 200.
    Honour,
    /// Sends the whole body with 200 whatever was asked.
    IgnoreRange,
    /// Sends this many bytes of the asked range, then closes.
    DropAfter(usize),
    /// Sends this many bytes, then goes quiet until the client gives up.
    StallAfter(usize),
    /// A 206 from this start whatever was asked.
    RangeFrom(usize),
    /// A 206 with the right range and the wrong total.
    WrongTotal,
    /// A 200 that announces more bytes than the pin.
    LongerLength,
    /// A 200 without a length that sends more bytes than the pin.
    LongerBody,
    /// The whole body with one byte changed.
    ChangedByte,
    Status(u16),
    Redirect(String),
}

#[derive(Clone)]
struct Fake {
    port: u16,
    replies: Arc<Mutex<VecDeque<Reply>>>,
    ranges: Arc<Mutex<Vec<Option<String>>>>,
}

impl Fake {
    async fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self {
            port: listener.local_addr().unwrap().port(),
            replies: Arc::new(Mutex::new(replies.into())),
            ranges: Arc::default(),
        };
        let served = fake.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(served.clone().serve(stream));
            }
        });
        fake
    }

    fn url(&self) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}/t3-test.tar.gz", self.port)).unwrap()
    }

    fn requests(&self) -> Vec<Option<String>> {
        self.ranges.lock().unwrap().clone()
    }

    async fn serve(self, mut stream: TcpStream) {
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).await.unwrap_or(0) == 1 {
            request.push(byte[0]);
        }
        let text = String::from_utf8_lossy(&request).to_lowercase();
        let start = text.lines().find_map(|l| l.strip_prefix("range: bytes=")).map(|r| {
            r.trim_end_matches('-').parse::<usize>().unwrap()
        });
        self.ranges.lock().unwrap().push(start.map(|s| format!("bytes={s}-")));
        let reply = self.replies.lock().unwrap().pop_front().unwrap_or(Reply::Honour);
        let body = body();
        let partial = |from: usize, total: usize| {
            format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{total}\r\nConnection: close\r\n\r\n",
                SIZE - from,
                SIZE - 1
            )
        };
        let whole = |length: usize| {
            format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
        };
        let from = start.unwrap_or(0);
        let (head, payload): (String, Vec<u8>) = match reply.clone() {
            Reply::Honour | Reply::DropAfter(_) | Reply::StallAfter(_) => match start {
                Some(s) => (partial(s, SIZE), body[s..].to_vec()),
                None => (whole(SIZE), body.clone()),
            },
            Reply::IgnoreRange => (whole(SIZE), body.clone()),
            Reply::RangeFrom(s) => (partial(s, SIZE), body[s..].to_vec()),
            Reply::WrongTotal => (partial(from, SIZE + 1), body[from..].to_vec()),
            Reply::LongerLength => (whole(SIZE + 10), [body.clone(), vec![0; 10]].concat()),
            Reply::LongerBody => (
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_owned(),
                [body.clone(), vec![0; 100]].concat(),
            ),
            Reply::ChangedByte => {
                let mut changed = body.clone();
                changed[SIZE / 2] ^= 1;
                (whole(SIZE), changed)
            }
            Reply::Status(code) => (format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), vec![]),
            Reply::Redirect(location) => (
                format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                vec![],
            ),
        };
        let _ = stream.write_all(head.as_bytes()).await;
        match reply {
            Reply::DropAfter(n) => {
                let _ = stream.write_all(&payload[..n.min(payload.len())]).await;
            }
            Reply::StallAfter(n) => {
                let _ = stream.write_all(&payload[..n.min(payload.len())]).await;
                let _ = stream.flush().await;
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            _ => {
                let _ = stream.write_all(&payload).await;
            }
        }
        let _ = stream.shutdown().await;
    }
}

struct Run {
    result: Result<VerifiedArchive, DownloadFailure>,
    events: Vec<DownloadEvent>,
}

async fn run(downloads: &Path, url: Url, cancel: watch::Receiver<bool>) -> Run {
    let mut events = Vec::new();
    let result = download_release_archive(&asset(), url, downloads, &config(), cancel, |e| events.push(e)).await;
    Run { result, events }
}

async fn download(downloads: &Path, url: Url) -> Run {
    let (_keep, cancel) = watch::channel(false);
    run(downloads, url, cancel).await
}

fn retries(run: &Run) -> Vec<RetryReason> {
    run.events
        .iter()
        .filter_map(|e| match e {
            DownloadEvent::Retrying { reason, .. } => Some(*reason),
            DownloadEvent::Progress { .. } => None,
        })
        .collect()
}

fn paths(folder: &Path) -> PartialPaths {
    PartialPaths::new(folder, &asset())
}

#[tokio::test]
async fn a_whole_download_verifies_and_reports_progress() {
    let fake = Fake::start(vec![]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    let archive = run.result.unwrap();
    assert_eq!(fs::read(archive.path()).unwrap(), body());
    assert!(run.events.iter().all(|e| matches!(e, DownloadEvent::Progress { total, .. } if *total == SIZE as u64)));
    assert_eq!(fake.requests(), vec![None]);
}

#[tokio::test]
async fn a_dropped_connection_resumes_with_range_and_reason_lost() {
    let fake = Fake::start(vec![Reply::DropAfter(4000)]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(retries(&run), vec![RetryReason::Lost]);
    assert_eq!(fake.requests(), vec![None, Some("bytes=4000-".to_owned())]);
}

#[tokio::test]
async fn a_stall_past_the_read_timeout_is_retried_and_resumed() {
    let fake = Fake::start(vec![Reply::StallAfter(3000)]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(retries(&run), vec![RetryReason::Lost]);
    assert_eq!(fake.requests()[1], Some("bytes=3000-".to_owned()));
}

#[tokio::test]
async fn a_server_that_ignores_range_restarts_from_zero() {
    let fake = Fake::start(vec![Reply::DropAfter(4000), Reply::IgnoreRange]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(fs::read(run.result.unwrap().path()).unwrap(), body());
}

#[tokio::test]
async fn a_wrong_content_range_restarts_once_then_fails() {
    let fake = Fake::start(vec![Reply::DropAfter(4000), Reply::RangeFrom(0)]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(fake.requests()[2], None, "restarted from zero");

    let fake = Fake::start(vec![Reply::DropAfter(4000), Reply::RangeFrom(0), Reply::DropAfter(100), Reply::WrongTotal]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(run.result.unwrap_err(), DownloadFailure::SizeMismatch);
    assert!(!paths(folder.path()).partial.exists());
}

#[tokio::test]
async fn more_bytes_than_the_pin_are_refused_and_never_written() {
    for replies in [vec![Reply::LongerLength, Reply::LongerLength], vec![Reply::LongerBody]] {
        let fake = Fake::start(replies).await;
        let folder = tempfile::tempdir().unwrap();
        let run = download(folder.path(), fake.url()).await;
        assert_eq!(run.result.unwrap_err(), DownloadFailure::SizeMismatch);
        assert!(!paths(folder.path()).partial.exists());
        assert!(run.events.iter().all(|e| !matches!(e, DownloadEvent::Progress { received, .. } if *received > SIZE as u64)));
    }
}

#[tokio::test]
async fn one_changed_byte_fails_the_checksum_and_deletes_the_partial() {
    let fake = Fake::start(vec![Reply::ChangedByte]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(run.result.unwrap_err(), DownloadFailure::ChecksumMismatch);
    assert!(!paths(folder.path()).partial.exists());
    assert!(!paths(folder.path()).record.exists());
}

#[tokio::test]
async fn redirects_must_stay_on_https_and_stop_after_five_hops() {
    let fake = Fake::start(vec![Reply::Redirect("http://example.invalid/t3-test.tar.gz".to_owned())]).await;
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(download(folder.path(), fake.url()).await.result.unwrap_err(), DownloadFailure::InsecureRedirect);

    let fake = Fake::start(vec![]).await;
    let next = format!("http://127.0.0.1:{}/t3-test.tar.gz", fake.port);
    *fake.replies.lock().unwrap() = vec![Reply::Redirect(next.clone()); 6].into();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(run.result.unwrap_err(), DownloadFailure::InsecureRedirect);

    let fake = Fake::start(vec![]).await;
    let next = format!("http://127.0.0.1:{}/t3-test.tar.gz", fake.port);
    *fake.replies.lock().unwrap() = vec![Reply::Redirect(next); 5].into();
    assert!(download(folder.path(), fake.url()).await.result.is_ok());
}

#[tokio::test]
async fn not_found_fails_release_missing_without_a_retry() {
    let fake = Fake::start(vec![Reply::Status(404)]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(run.result.unwrap_err(), DownloadFailure::ReleaseMissing);
    assert_eq!(fake.requests().len(), 1);
}

#[tokio::test]
async fn a_server_error_is_retried_then_fails_network() {
    let fake = Fake::start(vec![Reply::Status(503); 4]).await;
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(run.result.as_ref().unwrap_err(), &DownloadFailure::Network);
    assert_eq!(retries(&run), vec![RetryReason::Lost; 3]);
}

#[tokio::test]
async fn no_connection_retries_three_times_with_reason_connect_then_fails_offline() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = Url::parse(&format!("http://127.0.0.1:{port}/t3-test.tar.gz")).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let run = download(folder.path(), url).await;
    assert_eq!(run.result.as_ref().unwrap_err(), &DownloadFailure::Offline);
    assert_eq!(retries(&run), vec![RetryReason::Connect; 3]);
}

/// Pauses a download with Cancel after the fake has sent `sent` bytes.
async fn paused(folder: &Path, sent: usize) -> u64 {
    let fake = Fake::start(vec![Reply::StallAfter(sent)]).await;
    let (stop, cancel) = watch::channel(false);
    let url = fake.url();
    let downloads = folder.to_owned();
    let task = tokio::spawn(async move { run(&downloads, url, cancel).await.result });
    let partial = paths(folder).partial;
    while fs::metadata(&partial).map(|m| m.len()).unwrap_or(0) < sent as u64 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    stop.send(true).unwrap();
    match task.await.unwrap() {
        Err(DownloadFailure::Cancelled { partial_bytes }) => partial_bytes,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn cancel_keeps_the_partial_and_records_synced_bytes() {
    let folder = tempfile::tempdir().unwrap();
    let kept = paused(folder.path(), 2500).await;
    assert_eq!(kept, 2500);
    assert_eq!(paths(folder.path()).synced_bytes(&asset()), 2500);
    assert_eq!(fs::read(paths(folder.path()).partial).unwrap(), body()[..2500]);
}

#[tokio::test]
async fn bytes_after_the_last_sync_are_dropped_before_resume() {
    let folder = tempfile::tempdir().unwrap();
    paused(folder.path(), 2500).await;
    let mut partial = fs::OpenOptions::new().append(true).open(paths(folder.path()).partial).unwrap();
    std::io::Write::write_all(&mut partial, b"unsynced junk").unwrap();
    let fake = Fake::start(vec![]).await;
    let run = download(folder.path(), fake.url()).await;
    assert_eq!(fs::read(run.result.unwrap().path()).unwrap(), body());
    assert_eq!(fake.requests(), vec![Some("bytes=2500-".to_owned())]);
}

#[tokio::test]
async fn a_complete_partial_needs_no_request() {
    let fake = Fake::start(vec![]).await;
    let folder = tempfile::tempdir().unwrap();
    download(folder.path(), fake.url()).await.result.unwrap();
    let run = download(folder.path(), fake.url()).await;
    assert!(run.result.is_ok());
    assert_eq!(fake.requests().len(), 1);
}

#[tokio::test]
async fn importing_beside_a_paused_partial_leaves_it_untouched() {
    let folder = tempfile::tempdir().unwrap();
    paused(folder.path(), 2500).await;
    let before = (fs::read(paths(folder.path()).partial).unwrap(), fs::read(paths(folder.path()).record).unwrap());
    let chosen = tempfile::tempdir().unwrap();
    let right = chosen.path().join("right.tar.gz");
    fs::write(&right, body()).unwrap();
    let wrong = chosen.path().join("wrong.tar.gz");
    fs::write(&wrong, &body()[..SIZE - 1]).unwrap();

    assert_eq!(import_archive_file(&wrong, &asset(), folder.path()).unwrap_err(), DownloadFailure::WrongFile);
    assert!(!import_path(folder.path(), &asset()).exists());
    let archive = import_archive_file(&right, &asset(), folder.path()).unwrap();
    assert_eq!(archive.path(), import_path(folder.path(), &asset()));
    assert_eq!(fs::read(&right).unwrap(), body(), "the chosen file is unchanged");
    let after = (fs::read(paths(folder.path()).partial).unwrap(), fs::read(paths(folder.path()).record).unwrap());
    assert_eq!(before, after);
}
