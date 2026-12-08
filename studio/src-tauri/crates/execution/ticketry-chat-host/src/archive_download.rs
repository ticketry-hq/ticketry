//! Downloads the pinned release archive to a resumable, size-capped partial (D-35).
//!
//! One dedicated client: connect timeout 15 s, read (stall) timeout 30 s, no
//! total timeout, identity encoding, at most five redirects with every hop on
//! https (or loopback http for tests). A partial survives Cancel and quit with
//! `downloads/<asset>.partial.json` recording the length at the last fsync;
//! a resume trusts only those bytes and asks for the rest with `Range`. The
//! writer never writes past the pinned size, and the finished file is hashed
//! before anything opens it as an archive.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use reqwest::header::{ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use reqwest::{redirect, StatusCode, Url};
use tokio::sync::watch;

use crate::archive_unpack::{ArchiveCheck, VerifiedArchive};
use crate::download_partial::{PartialPaths, PartialWriter};
use crate::install_status::RetryReason;
use crate::release_pin::{is_allowed_scheme, ReleaseAsset};

const MAX_REDIRECTS: usize = 5;

/// Timeouts, retry waits and sync interval; tests shorten them.
#[derive(Clone, Debug)]
pub(crate) struct DownloadConfig {
    pub(crate) connect_timeout: Duration,
    pub(crate) read_timeout: Duration,
    pub(crate) retry_waits: [Duration; 3],
    pub(crate) sync_every: u64,
    pub(crate) user_agent: String,
    pub(crate) environment_proxies: bool,
}

impl DownloadConfig {
    pub(crate) fn new(app_version: &str) -> Self {
        Self {
            connect_timeout: Duration::from_secs(15),
            read_timeout: Duration::from_secs(30),
            retry_waits: [2, 4, 8].map(Duration::from_secs),
            sync_every: 32 << 20,
            user_agent: format!("Ticketry/{app_version}"),
            environment_proxies: true,
        }
    }
}

/// What the download reports while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DownloadEvent {
    Progress { received: u64, total: u64, attempt: u32 },
    Retrying { in_seconds: u64, attempt: u32, reason: RetryReason },
}

/// How a download or import ended without a verified archive.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DownloadFailure {
    Cancelled { partial_bytes: u64 },
    Offline,
    Network,
    ReleaseMissing,
    InsecureRedirect,
    SizeMismatch,
    ChecksumMismatch,
    DiskFull,
    WriteFailed,
    WrongFile,
}

impl DownloadFailure {
    pub(crate) fn from_io(error: &io::Error) -> Self {
        if error.raw_os_error() == Some(libc::ENOSPC) {
            Self::DiskFull
        } else {
            Self::WriteFailed
        }
    }
}

/// The client D-35 describes.
fn client(config: &DownloadConfig) -> reqwest::Client {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_REDIRECTS || !is_allowed_scheme(attempt.url()) {
            attempt.error(RedirectRefused)
        } else {
            attempt.follow()
        }
    });
    let mut builder = reqwest::Client::builder()
        .connect_timeout(config.connect_timeout)
        .read_timeout(config.read_timeout)
        .user_agent(config.user_agent.clone())
        .redirect(policy);
    if !config.environment_proxies {
        builder = builder.no_proxy();
    }
    builder.build().expect("the download client builds")
}

#[derive(Debug)]
struct RedirectRefused;

impl std::fmt::Display for RedirectRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("redirect refused: not https, or more than five hops")
    }
}

impl std::error::Error for RedirectRefused {}

/// How one request attempt ended when it did not finish the file.
enum Attempt {
    Retry(RetryReason),
    Restart,
    Fail(DownloadFailure),
}

/// Downloads (or resumes) the asset from `url` into `downloads/` and returns
/// the verified archive. Cancel keeps the partial with its synced length.
pub(crate) async fn download_release_archive(
    asset: &ReleaseAsset,
    url: Url,
    downloads: &Path,
    config: &DownloadConfig,
    mut cancel: watch::Receiver<bool>,
    mut events: impl FnMut(DownloadEvent),
) -> Result<VerifiedArchive, DownloadFailure> {
    fs::create_dir_all(downloads).map_err(|e| DownloadFailure::from_io(&e))?;
    let paths = PartialPaths::new(downloads, asset);
    let synced = paths.synced_bytes(asset);
    let mut writer = PartialWriter::open(&paths, asset, synced, config.sync_every)?;
    let client = client(config);
    let (mut attempt, mut restarts, mut connected) = (1u32, 0u32, false);
    while writer.length < asset.bytes {
        let outcome = tokio::select! {
            outcome = fetch(&client, &url, asset, &mut writer, attempt, &mut connected, &mut events) => Some(outcome),
            () = cancelled(&mut cancel) => None,
        };
        let Some(outcome) = outcome else {
            return Err(writer.cancel());
        };
        let reason = match outcome {
            Ok(()) => continue,
            Err(Attempt::Fail(failure)) => {
                if failure == DownloadFailure::SizeMismatch {
                    paths.remove();
                } else {
                    writer.sync()?;
                }
                return Err(failure);
            }
            Err(Attempt::Restart) => {
                restarts += 1;
                writer.restart()?;
                if restarts > 1 {
                    paths.remove();
                    return Err(DownloadFailure::SizeMismatch);
                }
                continue;
            }
            Err(Attempt::Retry(reason)) => reason,
        };
        writer.sync()?;
        let Some(wait) = config.retry_waits.get(attempt as usize - 1).copied() else {
            return Err(if connected { DownloadFailure::Network } else { DownloadFailure::Offline });
        };
        attempt += 1;
        events(DownloadEvent::Retrying { in_seconds: wait.as_secs().max(1), attempt, reason });
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = cancelled(&mut cancel) => return Err(writer.cancel()),
        }
    }
    writer.sync()?;
    drop(writer);
    match VerifiedArchive::check(&paths.partial, asset.bytes, &asset.sha256) {
        Ok(archive) => Ok(archive),
        Err(ArchiveCheck::Io(error)) => Err(DownloadFailure::from_io(&error)),
        Err(ArchiveCheck::Size) => {
            paths.remove();
            Err(DownloadFailure::SizeMismatch)
        }
        Err(ArchiveCheck::Checksum) => {
            paths.remove();
            Err(DownloadFailure::ChecksumMismatch)
        }
    }
}

/// Resolves when Cancel is pressed; never when the sender is gone.
pub(crate) async fn cancelled(cancel: &mut watch::Receiver<bool>) {
    if cancel.wait_for(|stop| *stop).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// One request: resume from the writer's length and append what arrives.
async fn fetch(
    client: &reqwest::Client,
    url: &Url,
    asset: &ReleaseAsset,
    writer: &mut PartialWriter,
    attempt: u32,
    connected: &mut bool,
    events: &mut impl FnMut(DownloadEvent),
) -> Result<(), Attempt> {
    let total = asset.bytes;
    let mut request = client.get(url.clone()).header(ACCEPT_ENCODING, "identity");
    if writer.length > 0 {
        request = request.header(RANGE, format!("bytes={}-", writer.length));
    }
    let mut response = request.send().await.map_err(|e| classify(&e, connected))?;
    *connected = true;
    let status = response.status();
    match status {
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
            return Err(Attempt::Fail(DownloadFailure::ReleaseMissing))
        }
        StatusCode::RANGE_NOT_SATISFIABLE if writer.length == total => return Ok(()),
        StatusCode::RANGE_NOT_SATISFIABLE => return Err(Attempt::Restart),
        StatusCode::PARTIAL_CONTENT => {
            let expected = format!("bytes {}-{}/{}", writer.length, total - 1, total);
            if header_text(&response, CONTENT_RANGE).as_deref() != Some(expected.as_str()) {
                return Err(Attempt::Restart);
            }
        }
        StatusCode::OK => {
            if header_text(&response, CONTENT_LENGTH).is_some_and(|l| l != total.to_string()) {
                return Err(Attempt::Restart);
            }
            writer.truncate_to(0).map_err(Attempt::Fail)?;
        }
        s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => {
            return Err(Attempt::Retry(RetryReason::Lost))
        }
        _ => return Err(Attempt::Fail(DownloadFailure::Network)),
    }
    loop {
        match response.chunk().await {
            Ok(Some(bytes)) => {
                writer.append(&bytes).map_err(Attempt::Fail)?;
                events(DownloadEvent::Progress { received: writer.length, total, attempt });
            }
            Ok(None) if writer.length == total => return Ok(()),
            Ok(None) => return Err(Attempt::Retry(RetryReason::Lost)),
            Err(_) => return Err(Attempt::Retry(RetryReason::Lost)),
        }
    }
}

fn header_text(response: &reqwest::Response, name: reqwest::header::HeaderName) -> Option<String> {
    response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
}

fn classify(error: &reqwest::Error, connected: &mut bool) -> Attempt {
    let mut source: Option<&dyn std::error::Error> = Some(error);
    while let Some(current) = source {
        if current.is::<RedirectRefused>() {
            return Attempt::Fail(DownloadFailure::InsecureRedirect);
        }
        source = current.source();
    }
    if error.is_redirect() {
        return Attempt::Fail(DownloadFailure::InsecureRedirect);
    }
    if error.is_connect() {
        Attempt::Retry(RetryReason::Connect)
    } else {
        *connected = true;
        Attempt::Retry(RetryReason::Lost)
    }
}

#[cfg(test)]
#[path = "archive_download_tests.rs"]
mod tests;
