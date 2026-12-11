//! The local default for preparing new chats. Older profiles may still
//! have the retired exclusive server-mode record.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::host_config::chat_host_dir;
use crate::private_file::{read_if_present, write_private};

/// Which chat server Ticketry's chats run on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerMode {
    /// The T3 server Ticketry installs, starts and stops.
    #[default]
    BuiltIn,
    /// The T3 server the user's T3 Code app runs.
    Attached,
}

#[derive(Serialize, Deserialize)]
struct StoredMode {
    mode: ServerMode,
}

fn mode_path(data_dir: &Path) -> PathBuf {
    chat_host_dir(data_dir).join("server-mode.json")
}

/// The saved mode. A missing, unreadable or unknown file is built-in.
pub fn read_server_mode(data_dir: &Path) -> ServerMode {
    read_if_present(&mode_path(data_dir))
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<StoredMode>(&bytes).ok())
        .map(|stored| stored.mode)
        .unwrap_or_default()
}

/// Saves `mode` (0600, temporary file then rename).
pub fn write_server_mode(data_dir: &Path, mode: ServerMode) -> io::Result<()> {
    let bytes = serde_json::to_vec(&StoredMode { mode }).map_err(io::Error::other)?;
    write_private(&mode_path(data_dir), &bytes)
}

/// The default for new chats. Existing runs retain their environment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatDeviceDefault {
    pub mode: ServerMode,
    pub environment_id: Option<String>,
}

fn default_path(data_dir: &Path) -> PathBuf {
    chat_host_dir(data_dir).join("chat-device-default.json")
}

pub fn read_chat_device_default(data_dir: &Path) -> Option<ChatDeviceDefault> {
    if let Some(default) = read_if_present(&default_path(data_dir))
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    {
        return Some(default);
    }
    let bytes = read_if_present(&mode_path(data_dir)).ok().flatten()?;
    let mode = serde_json::from_slice::<StoredMode>(&bytes).ok()?.mode;
    let environment_id = if mode == ServerMode::Attached {
        crate::saved_connection(data_dir).map(|connection| connection.environment_id)
    } else {
        None
    };
    Some(ChatDeviceDefault {
        mode,
        environment_id,
    })
}

pub fn write_chat_device_default(data_dir: &Path, default: &ChatDeviceDefault) -> io::Result<()> {
    let bytes = serde_json::to_vec(default).map_err(io::Error::other)?;
    write_private(&default_path(data_dir), &bytes)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn server_mode_round_trips_with_mode_0600_and_its_wire_names() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_server_mode(dir.path()), ServerMode::BuiltIn);
        write_server_mode(dir.path(), ServerMode::Attached).unwrap();
        assert_eq!(read_server_mode(dir.path()), ServerMode::Attached);
        let path = mode_path(dir.path());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"mode":"attached"}"#
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        write_server_mode(dir.path(), ServerMode::BuiltIn).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"mode":"builtIn"}"#
        );
    }

    #[test]
    fn server_mode_garbage_or_an_unknown_mode_reads_as_built_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = mode_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for text in ["not json", r#"{"mode":"remote"}"#, "{}"] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read_server_mode(dir.path()), ServerMode::BuiltIn, "{text}");
        }
    }
}
