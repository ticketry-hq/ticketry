//! How an install run stops short of `installed`, as an install failure reason.

use std::io;

use crate::archive_download::DownloadFailure;
use crate::install_status::InstallFailureReason as Reason;

/// How a run stopped short of `installed`.
pub(crate) enum Stop {
    Cancelled,
    /// The reason, and `(needed, available)` for a failed space check.
    Failed(Reason, Option<(u64, u64)>),
}

impl From<DownloadFailure> for Stop {
    fn from(failure: DownloadFailure) -> Self {
        Self::Failed(
            match failure {
                DownloadFailure::Cancelled { .. } => return Self::Cancelled,
                DownloadFailure::Offline => Reason::Offline,
                DownloadFailure::Network => Reason::Network,
                DownloadFailure::ReleaseMissing => Reason::ReleaseMissing,
                DownloadFailure::InsecureRedirect => Reason::InsecureRedirect,
                DownloadFailure::SizeMismatch => Reason::SizeMismatch,
                DownloadFailure::ChecksumMismatch => Reason::ChecksumMismatch,
                DownloadFailure::DiskFull => Reason::DiskFull,
                DownloadFailure::WriteFailed => Reason::WriteFailed,
                DownloadFailure::WrongFile => Reason::WrongFile,
            },
            None,
        )
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        DownloadFailure::from_io(&error).into()
    }
}

/// Runs blocking file work off the async threads.
pub(crate) async fn blocking(work: impl FnOnce() -> io::Result<()> + Send + 'static) -> Result<(), Stop> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result.map_err(Stop::from),
        Err(_) => Err(Stop::Failed(Reason::WriteFailed, None)),
    }
}
