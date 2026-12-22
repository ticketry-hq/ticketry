//! The development file that stands in for a supervised sidecar: used only when
//! no supervised host is configured (`TICKETRY_T3_EXECUTABLE` unset).
//!
//! `TICKETRY_AGENT_CHAT_DEV` names a JSON file:
//!
//! ```json
//! {
//!   "origin": "http://127.0.0.1:47313",
//!   "environmentId": "bd74c290-…",
//!   "threads": { "<agent run id>": "<thread id>" },
//!   "bearerTokenFile": "/absolute/path/session.token",
//!   "pairingCommand": ["/absolute/path/mint-pairing.sh"]
//! }
//! ```
//!
//! The bearer token file and the pairing command are secrets by reference; they
//! never leave this crate through [`PublicChatEndpoint`].

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Environment variable naming the development file.
pub const DEV_ENDPOINT_VARIABLE: &str = "TICKETRY_AGENT_CHAT_DEV";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DevEndpointFile {
    origin: String,
    environment_id: String,
    #[serde(default)]
    threads: BTreeMap<String, String>,
    bearer_token_file: PathBuf,
    pairing_command: Vec<String>,
}

/// A validated development endpoint.
#[derive(Clone, PartialEq, Eq)]
pub struct DevEndpoint {
    origin: String,
    environment_id: String,
    threads: BTreeMap<String, String>,
    bearer_token_file: PathBuf,
    pairing_command: Vec<String>,
}

/// What a page may know: no token path, no command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicChatEndpoint {
    pub origin: String,
    pub environment_id: String,
    pub threads: BTreeMap<String, String>,
}

/// Why the development file could not be used. Never carries file contents.
#[derive(Debug, PartialEq, Eq)]
pub enum DevEndpointError {
    Unreadable {
        path: PathBuf,
        reason: String,
    },
    Malformed {
        path: PathBuf,
        reason: String,
    },
    Invalid {
        path: PathBuf,
        field: &'static str,
        reason: &'static str,
    },
}

impl fmt::Display for DevEndpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { path, reason } => {
                write!(f, "cannot read {}: {reason}", path.display())
            }
            Self::Malformed { path, reason } => {
                write!(
                    f,
                    "{} is not a chat endpoint file: {reason}",
                    path.display()
                )
            }
            Self::Invalid {
                path,
                field,
                reason,
            } => {
                write!(f, "{}: {field} {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for DevEndpointError {}

impl fmt::Debug for DevEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DevEndpoint")
            .field("origin", &self.origin)
            .field("environment_id", &self.environment_id)
            .field("threads", &self.threads.len())
            .finish_non_exhaustive()
    }
}

impl DevEndpoint {
    /// Reads the file named by [`DEV_ENDPOINT_VARIABLE`]. `Ok(None)` when the
    /// variable is unset or empty: chat is off for this launch.
    pub fn from_environment() -> Result<Option<Self>, DevEndpointError> {
        match std::env::var_os(DEV_ENDPOINT_VARIABLE) {
            Some(path) if !path.is_empty() => Self::from_file(Path::new(&path)).map(Some),
            _ => Ok(None),
        }
    }

    /// Reads and validates one development file.
    pub fn from_file(path: &Path) -> Result<Self, DevEndpointError> {
        let text = std::fs::read_to_string(path).map_err(|error| DevEndpointError::Unreadable {
            path: path.to_owned(),
            reason: error.kind().to_string(),
        })?;
        let file: DevEndpointFile =
            serde_json::from_str(&text).map_err(|error| DevEndpointError::Malformed {
                path: path.to_owned(),
                // serde_json errors name the position and expected type, not the value.
                reason: format!(
                    "line {} column {}: {}",
                    error.line(),
                    error.column(),
                    error.classify_reason()
                ),
            })?;
        let invalid = |field, reason| DevEndpointError::Invalid {
            path: path.to_owned(),
            field,
            reason,
        };
        let origin = loopback_origin(&file.origin).ok_or_else(|| {
            invalid(
                "origin",
                "must be http://127.0.0.1:<port> or http://localhost:<port>",
            )
        })?;
        if !is_route_segment(&file.environment_id) {
            return Err(invalid("environmentId", "must be one URL path segment"));
        }
        if file
            .threads
            .iter()
            .any(|(run, thread)| run.is_empty() || !is_thread_id(thread))
        {
            return Err(invalid("threads", "must map run ids to T3 thread ids"));
        }
        if !file.bearer_token_file.is_absolute() {
            return Err(invalid("bearerTokenFile", "must be an absolute path"));
        }
        match file.pairing_command.first() {
            Some(program) if Path::new(program).is_absolute() => {}
            _ => {
                return Err(invalid(
                    "pairingCommand",
                    "must start with an absolute program path",
                ))
            }
        }
        Ok(Self {
            origin,
            environment_id: file.environment_id,
            threads: file.threads,
            bearer_token_file: file.bearer_token_file,
            pairing_command: file.pairing_command,
        })
    }

    /// The sidecar origin, without a trailing slash.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn environment_id(&self) -> &str {
        &self.environment_id
    }

    /// The thread hosting this agent run, if the file names one.
    pub fn thread_for_run(&self, agent_run_id: &str) -> Option<&str> {
        self.threads.get(agent_run_id).map(String::as_str)
    }

    /// The route path of a thread on this host: `/<environment>/<thread>`,
    /// the thread id encoded as one segment (see `ChatEndpoint::thread_path`).
    pub fn thread_path(&self, thread_id: &str) -> String {
        format!(
            "/{}/{}",
            self.environment_id,
            crate::thread_route::encode_component(thread_id)
        )
    }

    /// True when `url` is on this sidecar's origin.
    pub fn is_on_origin(&self, url: &str) -> bool {
        crate::chat_endpoint::url_on_origin(&self.origin, url)
    }

    pub fn public_view(&self) -> PublicChatEndpoint {
        PublicChatEndpoint {
            origin: self.origin.clone(),
            environment_id: self.environment_id.clone(),
            threads: self.threads.clone(),
        }
    }

    pub(crate) fn bearer_token_file(&self) -> &Path {
        &self.bearer_token_file
    }

    pub(crate) fn pairing_command(&self) -> &[String] {
        &self.pairing_command
    }
}

fn loopback_origin(origin: &str) -> Option<String> {
    let origin = origin.strip_suffix('/').unwrap_or(origin);
    let host_port = origin.strip_prefix("http://")?;
    let (host, port) = host_port.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    (matches!(host, "127.0.0.1" | "localhost") && port != 0)
        .then(|| format!("http://{host}:{port}"))
}

fn is_route_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && value != "."
        && value != ".."
}

/// A route segment, or T3's id for a delegated child, which also holds `:`
/// and `%`. [`DevEndpoint::thread_path`] encodes both.
fn is_thread_id(value: &str) -> bool {
    is_route_segment(&value.replace([':', '%'], "-"))
}

trait ClassifyReason {
    fn classify_reason(&self) -> &'static str;
}

impl ClassifyReason for serde_json::Error {
    fn classify_reason(&self) -> &'static str {
        match self.classify() {
            serde_json::error::Category::Io => "read failed",
            serde_json::error::Category::Syntax => "invalid JSON",
            serde_json::error::Category::Data => "missing or unexpected field",
            serde_json::error::Category::Eof => "file ends early",
        }
    }
}

#[cfg(test)]
#[path = "dev_endpoint_tests.rs"]
mod tests;
