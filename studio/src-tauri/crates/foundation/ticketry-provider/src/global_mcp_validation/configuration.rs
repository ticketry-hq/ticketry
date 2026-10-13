use super::{failed, skipped, GlobalMcpValidationOutcome};
use crate::{global_mcp::provider_installed, GlobalMcpRegistrationContext};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::Path,
};

const MAX_CONFIGURATION: usize = 1024 * 1024;

pub(super) fn read(
    path: &Path,
    provider: &str,
    context: GlobalMcpRegistrationContext<'_>,
) -> Result<Vec<u8>, GlobalMcpValidationOutcome> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(skipped(
                if provider_installed(provider, context.executable) {
                    "configuration_missing"
                } else {
                    "provider_not_installed"
                },
            ))
        }
        Ok(metadata) if !metadata.is_file() || metadata.file_type().is_symlink() => {
            return Err(failed("configuration_read_failed"))
        }
        Err(_) => return Err(failed("configuration_read_failed")),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|_| failed("configuration_read_failed"))?;
    let metadata = file
        .metadata()
        .map_err(|_| failed("configuration_read_failed"))?;
    if !metadata.is_file() || metadata.len() > MAX_CONFIGURATION as u64 {
        return Err(failed("configuration_read_failed"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_CONFIGURATION as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| failed("configuration_read_failed"))?;
    if bytes.len() > MAX_CONFIGURATION {
        return Err(failed("configuration_read_failed"));
    }
    Ok(bytes)
}
