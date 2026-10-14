//! Shell checks always execute in the pinned checkout, through the login shell.
use std::path::Path;

pub(crate) struct ShellResult {
    pub exit_code: i32,
    pub output: String,
    pub log_path: String,
    pub timed_out: bool,
}

pub(crate) async fn run(
    checkout: &Path,
    attempt_id: &str,
    command: &str,
    timeout_seconds: u64,
) -> Result<ShellResult, String> {
    use std::{
        io::{Read, Seek, SeekFrom},
        os::unix::process::CommandExt,
        process::Stdio,
    };
    if !checkout.is_dir() {
        return Err(format!("checkout_unavailable: {}", checkout.display()));
    }
    let logs = std::env::temp_dir().join("ticketry-pipeline-checks");
    std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let log_path = logs.join(format!("{attempt_id}.log"));
    let file = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| std::path::Path::new(s).is_absolute())
        .unwrap_or_else(|| "/bin/zsh".into());
    let mut process = tokio::process::Command::new(shell);
    process
        .args(["-l", "-c", command])
        .current_dir(checkout)
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(file))
        .kill_on_drop(true);
    process.as_std_mut().process_group(0);
    let mut child = process.spawn().map_err(|e| e.to_string())?;
    let group = ProcessGroup(child.id());
    let (status, timed_out) = match tokio::time::timeout(
        std::time::Duration::from_secs(timeout_seconds),
        child.wait(),
    )
    .await
    {
        Ok(status) => (status.map_err(|e| e.to_string())?, false),
        Err(_) => {
            group.kill();
            (child.wait().await.map_err(|e| e.to_string())?, true)
        }
    };
    // Also reap descendants which outlived their shell leader.
    drop(group);
    let mut file = std::fs::File::open(&log_path).map_err(|e| e.to_string())?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(16 * 1024)))
        .map_err(|e| e.to_string())?;
    let mut output = Vec::new();
    file.read_to_end(&mut output).map_err(|e| e.to_string())?;
    Ok(ShellResult {
        exit_code: status.code().unwrap_or(-1),
        output: String::from_utf8_lossy(&output).into_owned(),
        log_path: log_path.to_string_lossy().into_owned(),
        timed_out,
    })
}

/// kill_on_drop terminates the shell leader only; checks may spawn descendants.
struct ProcessGroup(Option<u32>);
impl ProcessGroup {
    fn kill(&self) {
        if let Some(pid) = self.0 {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
    }
}
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn a_failed_check_retains_its_exact_output_and_exit_code() {
        let checkout = tempfile::tempdir().unwrap();
        let result = super::run(
            checkout.path(),
            "attempt",
            "printf 'check failed\\n'; exit 7",
            10,
        )
        .await
        .unwrap();
        assert_eq!(result.exit_code, 7);
        assert_eq!(result.output, "check failed\n");
        assert_eq!(
            std::fs::read_to_string(result.log_path).unwrap(),
            "check failed\n"
        );
    }
}
