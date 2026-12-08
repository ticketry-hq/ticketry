//! One install at a time, from a download or a chosen file to a recorded,
//! read-only version folder, publishing its status throughout (D-37, D-43).
//!
//! Steps: collect leftovers; check free space (D-45); download or import
//! (D-35, D-42); verify and unpack into a new staging folder (D-36); strip
//! quarantine (D-39); fsync. Only then is the desktop's
//! [`InstallSupervision::before_replace`] awaited, and the version folder
//! replaced: an existing one is renamed to `trash-<hex>` and deleted, the
//! staging folder renamed into place, and the record written atomically. The
//! partial is deleted, `installed` published and `after_installed` awaited.
//! A crash leaves no record (the next launch cleans up) or a complete install.

use std::fs::{self, DirBuilder, File};
use std::future::Future;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use reqwest::Url;
use tokio::sync::watch;

use crate::archive_download::{download_release_archive, DownloadConfig, DownloadEvent};
use crate::archive_import::import_archive_file;
use crate::archive_unpack::{remove_tree, unpack_verified_archive, UnpackProgress, UnpackRefusal, VerifiedArchive};
use crate::download_partial::PartialPaths;
use crate::install_failure::{blocking, Stop};
use crate::install_layout::{available_bytes, collect_leftovers, replace_version, space_needed, RuntimeLayout};
use crate::install_record::{read_record, remove_record, InstallSource, RecordState};
use crate::install_status::{ChatHostInstallStatus as Status, InstallFailureReason as Reason, InstallRefusal};
use crate::installed_runtime_check::LaunchCheck;
use crate::quarantine_attribute::strip_quarantine;
use crate::release_pin::{t3_release_pin, T3ReleasePin};

/// Progress is published at most four times a second; state changes at once.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// What the desktop does around the replacement of a version folder.
pub trait InstallSupervision: Send + Sync {
    /// Before anything in `versions/` is deleted or renamed: hold a running
    /// supervisor and stop a recorded sidecar running from the pinned version
    /// folder. Must be idempotent: a reinstall whose download then fails keeps
    /// its hold until the next install succeeds.
    fn before_replace(&self) -> BoxFuture<'_, ()>;
    /// After the record is written and `installed` published: drop the hold
    /// and restart the supervisor, or start the host when none exists.
    fn after_installed(&self) -> BoxFuture<'_, ()>;
    /// A file install held the supervisor for a replacement that then failed:
    /// drop the hold that call took (not one kept from an earlier failed
    /// reinstall) and restart the supervisor.
    fn after_failed(&self) -> BoxFuture<'_, ()>;
}

/// Everything an installer is built from; tests supply their own.
pub(crate) struct InstallerParts {
    pub(crate) layout: RuntimeLayout,
    pub(crate) pin: &'static T3ReleasePin,
    pub(crate) url: Url,
    pub(crate) download: DownloadConfig,
    pub(crate) free_space: fn(&Path) -> io::Result<u64>,
}

enum Source {
    Download,
    File(PathBuf),
}

struct Running {
    cancel: watch::Sender<bool>,
    done: watch::Receiver<bool>,
}

/// The pinned runtime's installer for one owned data directory.
pub struct ChatHostInstaller {
    parts: InstallerParts,
    supervision: Arc<dyn InstallSupervision>,
    status: watch::Sender<Status>,
    running: Mutex<Option<Running>>,
    last_progress: Mutex<Option<Instant>>,
}

impl ChatHostInstaller {
    /// Collects leftovers and starts as `checking` when a record of the pin
    /// exists, `updateNeeded` when only another version's does, and
    /// `notInstalled` otherwise. The release URL honours
    /// `TICKETRY_T3_RELEASE_BASE_URL` (https, or loopback http).
    pub fn new(data_dir: &Path, app_version: &str, supervision: Arc<dyn InstallSupervision>) -> Arc<Self> {
        let pin = t3_release_pin();
        let url = pin.asset_url_from_environment().unwrap_or_else(|error| {
            eprintln!("[chat-host] {error}; using the pinned release URL");
            pin.asset_url(None).expect("the pin's URL is validated")
        });
        let parts = InstallerParts {
            layout: RuntimeLayout::for_data_dir(data_dir),
            pin,
            url,
            download: DownloadConfig::new(app_version),
            free_space: available_bytes,
        };
        Self::with_parts(parts, supervision)
    }

    pub(crate) fn with_parts(parts: InstallerParts, supervision: Arc<dyn InstallSupervision>) -> Arc<Self> {
        if let Err(error) = collect_leftovers(&parts.layout, parts.pin) {
            eprintln!("[chat-host] could not remove install leftovers: {}", error.kind());
        }
        let initial = idle_status(&parts, true);
        Arc::new(Self {
            parts,
            supervision,
            status: watch::Sender::new(initial),
            running: Mutex::new(None),
            last_progress: Mutex::new(None),
        })
    }

    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    /// Every status change, progress at most four times a second.
    pub fn subscribe(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }

    /// Turns `checking` into `installed` or `damaged`; nothing else changes.
    pub fn set_launch_check(&self, check: &LaunchCheck) {
        let next = match check {
            LaunchCheck::Installed(_) => Status::Installed { version: self.parts.pin.version.clone() },
            LaunchCheck::Damaged(_) => Status::Damaged,
        };
        self.status.send_if_modified(|status| {
            let checking = *status == Status::Checking;
            if checking {
                *status = next;
            }
            checking
        });
    }

    /// Records a failed pre-spawn hash of `t3`: the install is damaged.
    pub fn mark_damaged(&self) {
        if self.running.lock().unwrap().is_none() {
            self.status.send_replace(Status::Damaged);
        }
    }

    /// Downloads and installs the pin. Joins a running install; on a
    /// damaged install runs [`Self::reinstall`]; does nothing once installed.
    pub fn install(self: &Arc<Self>) -> Result<(), InstallRefusal> {
        let mut running = self.running.lock().unwrap();
        if running.is_some() {
            return Ok(());
        }
        match self.status() {
            Status::Damaged => self.start(&mut running, Source::Download, true),
            Status::Installed { .. } | Status::Checking => Ok(()),
            _ => self.start(&mut running, Source::Download, false),
        }
    }

    /// Installs from a chosen archive, which is copied and never changed.
    /// Like [`Self::install`] it does nothing once installed or while the
    /// launch check runs. Nothing is held, stopped or deleted until the file
    /// is verified and unpacked, so a wrong file leaves a damaged install as
    /// it was (D-42).
    pub fn install_from_file(self: &Arc<Self>, chosen: PathBuf) -> Result<(), InstallRefusal> {
        let mut running = self.running.lock().unwrap();
        if running.is_some() {
            return Err(InstallRefusal::Busy);
        }
        match self.status() {
            Status::Installed { .. } | Status::Checking => Ok(()),
            _ => self.start(&mut running, Source::File(chosen), false),
        }
    }

    /// Holds the host, deletes the version folder and its record, downloads.
    pub fn reinstall(self: &Arc<Self>) -> Result<(), InstallRefusal> {
        let mut running = self.running.lock().unwrap();
        if running.is_some() {
            return Err(InstallRefusal::Busy);
        }
        self.start(&mut running, Source::Download, true)
    }

    /// Stops a running download, keeping its partial. The future resolves
    /// once the run has ended and the partial is fsynced.
    pub fn cancel(&self) -> impl Future<Output = ()> + Send + 'static {
        let done = self.running.lock().unwrap().as_ref().map(|running| {
            let _ = running.cancel.send(true);
            running.done.clone()
        });
        async move {
            if let Some(mut done) = done {
                let _ = done.wait_for(|done| *done).await;
            }
        }
    }

    fn start(self: &Arc<Self>, slot: &mut Option<Running>, source: Source, replace: bool) -> Result<(), InstallRefusal> {
        let (cancel, cancel_rx) = watch::channel(false);
        let (done_tx, done) = watch::channel(false);
        *slot = Some(Running { cancel, done });
        let this = self.clone();
        tokio::spawn(async move {
            let end = match this.run(source, replace, cancel_rx).await {
                Ok(()) => None,
                Err(Stop::Cancelled) => Some(idle_status(&this.parts, false)),
                Err(Stop::Failed(reason, space)) => Some(Status::Failed {
                    reason,
                    partial_bytes: this.partial_bytes(),
                    needed: space.map(|(needed, _)| needed),
                    available: space.map(|(_, available)| available),
                }),
            };
            if let Some(status) = end {
                this.status.send_replace(status);
            }
            *this.running.lock().unwrap() = None;
            let _ = done_tx.send(true);
        });
        Ok(())
    }

    async fn run(self: &Arc<Self>, source: Source, replace: bool, cancel: watch::Receiver<bool>) -> Result<(), Stop> {
        let (pin, layout) = (self.parts.pin, self.parts.layout.clone());
        let mut held = false;
        if replace {
            self.supervision.before_replace().await;
            held = true;
            let layout = layout.clone();
            blocking(move || {
                remove_record(&layout, &pin.version)?;
                remove_tree(&layout.version_dir(&pin.version))
            })
            .await?;
        }
        let cleaned = layout.clone();
        blocking(move || {
            fs::create_dir_all(cleaned.root())?;
            collect_leftovers(&cleaned, pin)
        })
        .await?;
        let partial = self.partial_bytes();
        let needed = space_needed(pin, if matches!(source, Source::File(_)) { 0 } else { partial });
        let available = (self.parts.free_space)(layout.root())?;
        if available < needed {
            return Err(Stop::Failed(Reason::DiskFull, Some((needed, available))));
        }
        let (archive, kind) = self.obtain(source, partial, cancel).await?;
        let staging = layout.new_staging_dir();
        if let Err(stop) = self.unpack(archive, staging.clone()).await {
            let _ = blocking(move || remove_tree(&staging)).await;
            return Err(stop);
        }
        if !held {
            self.supervision.before_replace().await;
        }
        if let Err(stop) = blocking(move || replace_version(&layout, pin, &staging, kind)).await {
            if !held {
                self.supervision.after_failed().await;
            }
            return Err(stop);
        }
        self.status.send_replace(Status::Installed { version: pin.version.clone() });
        self.supervision.after_installed().await;
        Ok(())
    }

    /// A verified archive from the download (or its complete partial) or the chosen file.
    async fn obtain(&self, source: Source, partial: u64, cancel: watch::Receiver<bool>) -> Result<(VerifiedArchive, InstallSource), Stop> {
        let (asset, downloads) = (&self.parts.pin.asset, self.parts.layout.downloads());
        match source {
            Source::Download => {
                self.status.send_replace(if partial == asset.bytes {
                    Status::Verifying
                } else {
                    Status::Downloading { received: partial, total: asset.bytes, attempt: 1 }
                });
                let events = |event| self.on_download_event(event);
                let archive = download_release_archive(asset, self.parts.url.clone(), &downloads, &self.parts.download, cancel, events).await?;
                Ok((archive, InstallSource::Download))
            }
            Source::File(chosen) => {
                self.status.send_replace(Status::Verifying);
                let asset = asset.clone();
                let archive = tokio::task::spawn_blocking(move || import_archive_file(&chosen, &asset, &downloads))
                    .await
                    .map_err(|_| Stop::Failed(Reason::WriteFailed, None))??;
                Ok((archive, InstallSource::File))
            }
        }
    }

    fn on_download_event(&self, event: DownloadEvent) {
        match event {
            DownloadEvent::Progress { received, total, .. } if received == total => {
                self.status.send_replace(Status::Verifying);
            }
            DownloadEvent::Progress { received, total, attempt } => {
                self.progress(Status::Downloading { received, total, attempt });
            }
            DownloadEvent::Retrying { in_seconds, attempt, reason } => {
                self.status.send_replace(Status::Retrying { in_seconds, attempt, reason });
            }
        }
    }

    async fn unpack(self: &Arc<Self>, archive: VerifiedArchive, staging: PathBuf) -> Result<(), Stop> {
        let tree = &self.parts.pin.tree;
        self.status.send_replace(Status::Unpacking { files: 0, total_files: tree.files });
        let this = self.clone();
        let unpacked = tokio::task::spawn_blocking(move || -> Result<(), Stop> {
            DirBuilder::new().mode(0o700).create(&staging)?;
            let report = |p: UnpackProgress| this.progress(Status::Unpacking { files: p.files, total_files: p.total_files });
            unpack_verified_archive(&archive, &staging, &this.parts.pin.tree, report).map_err(|refusal| match refusal {
                UnpackRefusal::Refused { path, why } => {
                    eprintln!("[chat-host] archive entry refused ({why}): {path}");
                    Stop::Failed(Reason::ExtractRefused, None)
                }
                UnpackRefusal::TreeMismatch => Stop::Failed(Reason::TreeMismatch, None),
                UnpackRefusal::Write(error) => error.into(),
            })?;
            strip_quarantine(&staging)?;
            File::open(staging.join(&this.parts.pin.tree.executable))?.sync_all()?;
            File::open(&staging)?.sync_all()?;
            Ok(())
        });
        unpacked.await.map_err(|_| Stop::Failed(Reason::WriteFailed, None))?
    }

    fn progress(&self, status: Status) {
        self.progress_at(status, Instant::now());
    }

    /// Publishes `status` unless progress went out under 250 ms before `now`.
    fn progress_at(&self, status: Status, now: Instant) {
        let mut last = self.last_progress.lock().unwrap();
        if last.is_none_or(|at| now.duration_since(at) >= PROGRESS_INTERVAL) {
            *last = Some(now);
            self.status.send_replace(status);
        }
    }

    fn partial_bytes(&self) -> u64 {
        let asset = &self.parts.pin.asset;
        PartialPaths::new(&self.parts.layout.downloads(), asset).synced_bytes(asset)
    }
}

/// The status when nothing runs: `checking` (at construction) or `installed`
/// for a current record, `updateNeeded` for another version's, else
/// `notInstalled` with the partial's durable bytes.
fn idle_status(parts: &InstallerParts, at_launch: bool) -> Status {
    let asset = &parts.pin.asset;
    let partial_bytes = PartialPaths::new(&parts.layout.downloads(), asset).synced_bytes(asset);
    match read_record(&parts.layout, parts.pin) {
        RecordState::Current(_) if at_launch => Status::Checking,
        RecordState::Current(record) => Status::Installed { version: record.version },
        RecordState::OtherVersion(installed_version) => Status::UpdateNeeded { installed_version, partial_bytes },
        RecordState::Absent => Status::NotInstalled { partial_bytes, complete: partial_bytes == asset.bytes },
    }
}

#[cfg(test)]
#[path = "runtime_installer_rig.rs"]
mod rig;
#[cfg(test)]
#[path = "runtime_installer_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "runtime_installer_file_tests.rs"]
mod file_tests;
