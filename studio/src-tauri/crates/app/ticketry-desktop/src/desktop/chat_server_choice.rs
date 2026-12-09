//! The chat-server choice behind Settings (plan S6): read, Connect,
//! set the mode, Disconnect. Every answer is a page-facing value with no
//! secret field; the sign-in stays in `attached-server.json`.
//!
//! D17 is enforced here. A mode change, a Disconnect, and a Connect to a
//! server whose environment differs from the saved one are refused while
//! work blocks. After a mode change, the switch-pending flag shared with
//! the installed chat host refuses every new chat until restart; switching
//! back clears it, and is never refused, so the person can always return.

use std::path::PathBuf;
use std::sync::Arc;

use sea_orm::DatabaseConnection;
use serde::Serialize;
use ticketry_chat_host::{
    blocking_work, connect, disconnect_attached_server, read_server_mode, saved_connection,
    write_server_mode, AttachedHost, BlockingWork, ChatEndpoint, ChatHostStatus,
    ChatHostSupervisor, ConnectRefusal, ServerMode, SwitchPending,
};

use super::attached_chat_host::{LaunchChoice, LaunchMode};

/// What the commands act on, gathered from the desktop's state.
#[derive(Clone)]
pub(crate) struct ServerScene {
    pub(crate) data_dir: PathBuf,
    pub(crate) launch: LaunchChoice,
    pub(crate) switch: SwitchPending,
    pub(crate) attached: Option<Arc<AttachedHost>>,
    pub(crate) supervisor: Option<Arc<ChatHostSupervisor>>,
    pub(crate) database: Option<DatabaseConnection>,
}

/// What the page may show about the saved connection.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionView {
    pub(crate) server_version: String,
    pub(crate) protocol: u32,
    pub(crate) expires_at: chrono::DateTime<chrono::Utc>,
}

/// The page's view of the chat-server choice.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatServerState {
    pub(crate) saved_mode: ServerMode,
    pub(crate) launch_mode: LaunchMode,
    pub(crate) connection: Option<ConnectionView>,
    pub(crate) host_status: ChatHostStatus,
    pub(crate) blocking: BlockingWork,
    pub(crate) overridden_by: Option<&'static str>,
}

/// Why a command did not act. `message` is the sentence to show; neither
/// field ever carries a link, code or sign-in.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerRefusal {
    pub(crate) refused: &'static str,
    pub(crate) message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) blocking: Option<BlockingWork>,
}

/// A command's answer: the state after acting, or why not.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum ServerAnswer {
    State(ChatServerState),
    Disconnected {
        server: ChatServerState,
        #[serde(rename = "removedRunServers")]
        removed_run_servers: bool,
    },
    Refused(ServerRefusal),
}

const WORK_BLOCKS: &str =
    "Chat runs on this chat server are still live or being cleaned up. End them, then try again.";

fn work_blocks(blocking: BlockingWork) -> ServerAnswer {
    ServerAnswer::Refused(ServerRefusal {
        refused: "workBlocks",
        message: WORK_BLOCKS.to_owned(),
        blocking: Some(blocking),
    })
}

fn refusal(refused: &'static str, message: impl Into<String>) -> ServerAnswer {
    ServerAnswer::Refused(ServerRefusal {
        refused,
        message: message.into(),
        blocking: None,
    })
}

fn connect_code(refusal: &ConnectRefusal) -> &'static str {
    match refusal {
        ConnectRefusal::NotAPairingLink => "notAPairingLink",
        ConnectRefusal::NoPort => "noPort",
        ConnectRefusal::NotAnswering => "notAnswering",
        ConnectRefusal::NotT3 => "notT3",
        ConnectRefusal::ProtocolDiffers { .. } => "protocolDiffers",
        ConnectRefusal::Blocked(_) => "workBlocks",
        ConnectRefusal::LinkExpiredOrUsed => "linkExpiredOrUsed",
        ConnectRefusal::ExchangeFailed => "exchangeFailed",
        ConnectRefusal::MissingScopes(_) => "missingScopes",
    }
}

impl ServerScene {
    fn host_status(&self) -> ChatHostStatus {
        match (&self.attached, &self.supervisor) {
            (Some(host), _) => host.status(),
            (None, Some(supervisor)) => supervisor.status(),
            (None, None) => ChatHostStatus::Off,
        }
    }

    /// This launch's environment: the attached server's, or the built-in
    /// server's own home's. `None` when neither is known (every run counts).
    fn launch_environment(&self) -> Option<String> {
        match self.launch.mode {
            LaunchMode::Attached => self
                .attached
                .as_ref()
                .and_then(|host| host.endpoint())
                .map(|endpoint| endpoint.environment_id().to_owned())
                .or_else(|| saved_connection(&self.data_dir).map(|c| c.environment_id)),
            LaunchMode::BuiltIn => self.supervisor.as_ref().and_then(|supervisor| {
                supervisor
                    .endpoint()
                    .map(|endpoint| endpoint.environment_id().to_owned())
                    .or_else(|| supervisor.config().home_environment_id())
            }),
        }
    }

    /// True when this launch's host serves `environment` and is Ready, so
    /// its pending cleanups can run and therefore block.
    fn ready_for(&self, environment: Option<&str>) -> bool {
        self.host_status() == ChatHostStatus::Ready
            && environment.is_some()
            && self.launch_environment().as_deref() == environment
    }

    /// The work that blocks for `environment`; `None` when it cannot be
    /// read, which refuses as if work blocked.
    async fn blocking_for(&self, environment: Option<&str>) -> Option<BlockingWork> {
        let database = self.database.as_ref()?;
        blocking_work(database, environment, self.ready_for(environment))
            .await
            .ok()
    }

    /// The state the page shows. Polls the attached host at once.
    pub(crate) async fn read(&self) -> ChatServerState {
        if let Some(host) = &self.attached {
            host.check_now();
        }
        let environment = self.launch_environment();
        ChatServerState {
            saved_mode: read_server_mode(&self.data_dir),
            launch_mode: self.launch.mode,
            connection: saved_connection(&self.data_dir).map(|connection| ConnectionView {
                server_version: connection.server_version,
                protocol: connection.protocol,
                expires_at: connection.expires_at,
            }),
            host_status: self.host_status(),
            blocking: self
                .blocking_for(environment.as_deref())
                .await
                .unwrap_or_default(),
            overridden_by: self.launch.overridden_by,
        }
    }

    /// Saves `mode` for the next start. Leaving this launch's mode is
    /// refused while its work blocks; returning to it never is.
    pub(crate) async fn set_mode(&self, mode: ServerMode) -> ServerAnswer {
        let leaving = launch_mode_of(mode) != self.launch.mode;
        // Raised before the work is counted, so no launch starts between
        // the count and the save; put back if the change is refused.
        let before = self.switch.is_set();
        if leaving {
            self.switch.set(true);
        }
        if leaving && read_server_mode(&self.data_dir) != mode {
            let environment = self.launch_environment();
            match self.blocking_for(environment.as_deref()).await {
                Some(blocking) if !blocking.blocks() => {}
                Some(blocking) => {
                    self.switch.set(before);
                    return work_blocks(blocking);
                }
                None => {
                    self.switch.set(before);
                    return refusal("storage", "Ticketry could not read its chat runs.");
                }
            }
        }
        if write_server_mode(&self.data_dir, mode).is_err() {
            self.switch.set(before);
            return refusal("storage", "Ticketry could not save the chat server choice.");
        }
        self.switch.set(leaving);
        ServerAnswer::State(self.read().await)
    }

    /// Connect's guard (D17): a server other than `saved` is refused while
    /// the saved server's work blocks; the same server, or none saved, is not.
    pub(crate) async fn admit_server(
        &self,
        saved: Option<&str>,
        environment: &str,
    ) -> Result<(), BlockingWork> {
        let Some(saved) = saved.filter(|saved| *saved != environment) else {
            return Ok(());
        };
        match self.blocking_for(Some(saved)).await {
            Some(blocking) if !blocking.blocks() => Ok(()),
            Some(blocking) => Err(blocking),
            None => Err(BlockingWork::default()),
        }
    }

    /// Connects with a pasted link. A guard refusal comes before the code
    /// is exchanged, so the link is not spent; the same server replaces the
    /// sign-in in place.
    pub(crate) async fn connect(&self, link: &str) -> ServerAnswer {
        let saved = saved_connection(&self.data_dir).map(|c| c.environment_id);
        let mut held = None;
        let blocked = &mut held;
        let saved_environment = saved.as_deref();
        let guard = move |environment: String| {
            let (held, saved) = (blocked, saved_environment);
            async move {
                self.admit_server(saved, &environment).await.map_err(|blocking| {
                    *held = Some(blocking);
                    WORK_BLOCKS.to_owned()
                })
            }
        };
        let signed_in = match connect(link, guard).await {
            Ok(signed_in) => signed_in,
            Err(ConnectRefusal::Blocked(_)) => return work_blocks(held.unwrap_or_default()),
            Err(refused) => return refusal(connect_code(&refused), refused.to_string()),
        };
        if signed_in.save(&self.data_dir).is_err() {
            return refusal("storage", "Ticketry could not save the sign-in.");
        }
        ServerAnswer::State(self.read().await)
    }

    /// Disconnects the saved server, refused while its work blocks.
    pub(crate) async fn disconnect(&self) -> ServerAnswer {
        // As in `set_mode`: no launch starts between the count and the
        // removal; the flag is put back afterwards either way.
        let before = self.switch.is_set();
        self.switch.set(true);
        let answer = self.disconnect_counted().await;
        self.switch.set(before);
        answer
    }

    async fn disconnect_counted(&self) -> ServerAnswer {
        let saved = saved_connection(&self.data_dir).map(|c| c.environment_id);
        if saved.is_some() {
            match self.blocking_for(saved.as_deref()).await {
                Some(blocking) if !blocking.blocks() => {}
                Some(blocking) => return work_blocks(blocking),
                None => return refusal("storage", "Ticketry could not read its chat runs."),
            }
        }
        let host = self
            .attached
            .as_deref()
            .filter(|_| self.launch.mode == LaunchMode::Attached);
        match disconnect_attached_server(&self.data_dir, host).await {
            Ok(done) => ServerAnswer::Disconnected {
                server: self.read().await,
                removed_run_servers: done.removed_run_servers,
            },
            Err(_) => refusal("storage", "Ticketry could not remove the saved sign-in."),
        }
    }
}

fn launch_mode_of(mode: ServerMode) -> LaunchMode {
    match mode {
        ServerMode::Attached => LaunchMode::Attached,
        ServerMode::BuiltIn => LaunchMode::BuiltIn,
    }
}

#[cfg(test)]
#[path = "chat_server_choice_tests.rs"]
mod tests;
