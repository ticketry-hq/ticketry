//! Collect a tool's output under one deadline, including inherited pipes.

use std::io::{self, Read};
use std::process::{Child, Command, Output};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// How long a tool may run, and how much of each stream is kept.
#[derive(Clone, Copy)]
pub(super) struct OutputLimits {
    pub timeout: Duration,
    pub max_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CollectError {
    NotStarted,
    Unreadable,
    TimedOut,
}

pub(super) fn collect(command: &mut Command, limits: OutputLimits) -> Result<Output, CollectError> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let deadline = Instant::now() + limits.timeout;
    let mut process = ProbeProcess(command.spawn().map_err(|_| CollectError::NotStarted)?);
    let stdout = reader(
        process.0.stdout.take().ok_or(CollectError::Unreadable)?,
        limits.max_bytes,
    )?;
    let stderr = reader(
        process.0.stderr.take().ok_or(CollectError::Unreadable)?,
        limits.max_bytes,
    )?;
    loop {
        let status = process.0.try_wait().map_err(|_| CollectError::Unreadable)?;
        if let Some(status) = status {
            if stdout.is_finished() && stderr.is_finished() {
                return Ok(Output {
                    status,
                    stdout: finish(stdout)?,
                    stderr: finish(stderr)?,
                });
            }
        }
        if Instant::now() >= deadline {
            return Err(CollectError::TimedOut);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn reader(
    mut pipe: impl Read + Send + 'static,
    max_bytes: usize,
) -> Result<JoinHandle<io::Result<Vec<u8>>>, CollectError> {
    thread::Builder::new()
        .name("tool-output".to_owned())
        .spawn(move || {
            let mut output = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                let count = pipe.read(&mut buffer)?;
                if count == 0 {
                    return Ok(output);
                }
                let keep = count.min(max_bytes.saturating_sub(output.len()));
                output.extend_from_slice(&buffer[..keep]);
            }
        })
        .map_err(|_| CollectError::NotStarted)
}

fn finish(reader: JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>, CollectError> {
    reader
        .join()
        .map_err(|_| CollectError::Unreadable)?
        .map_err(|_| CollectError::Unreadable)
}

struct ProbeProcess(Child);

impl Drop for ProbeProcess {
    fn drop(&mut self) {
        #[cfg(unix)]
        // The probe owns its process group, including helpers retaining pipes.
        // SAFETY: the negative PID addresses only the group created above.
        unsafe {
            libc::kill(-(self.0.id() as libc::pid_t), libc::SIGKILL);
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
