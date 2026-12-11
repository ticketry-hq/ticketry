//! Settings reads and changes chat connections independently. The default
//! affects future launches, while existing runs stay with their environment.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use sea_orm::{DatabaseConnection, SqliteTransactionMode, TransactionOptions, TransactionTrait};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use ticketry_chat_host::{
    AttachedConnection, AttachedHost, BlockingWork, ChatDeviceDefault, ChatEndpoint,
    ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ConnectRefusal, EnvironmentRouter,
    ServerMode, blocking_work, connect, disconnect_attached_environment, read_chat_device_default,
    saved_connections, write_chat_device_default,
};

use super::attached_chat_host::{LaunchChoice, LaunchMode};
use super::service_state::DesktopServiceState;
use crate::agent_chat::AgentChatState;

/// What the commands act on, gathered from the desktop's state.
#[derive(Clone)]
pub(crate) struct ServerScene {
    pub(crate) data_dir: PathBuf,
    pub(crate) launch: LaunchChoice,
    pub(crate) attached: BTreeMap<String, Arc<AttachedHost>>,
    pub(crate) router: Option<Arc<EnvironmentRouter>>,
    pub(crate) supervisor: Option<Arc<ChatHostSupervisor>>,
    pub(crate) database: Option<DatabaseConnection>,
}

pub(crate) fn server_scene<R: Runtime>(app: &AppHandle<R>) -> Option<ServerScene> {
    let state = app.try_state::<DesktopServiceState>()?;
    let inputs = state
        .chat_host_start
        .lock()
        .expect("chat startup lock poisoned")
        .clone()?;
    let attached = state
        .attached_hosts
        .lock()
        .expect("attached host lock poisoned")
        .iter()
        .map(|(id, runtime)| (id.clone(), runtime.host.clone()))
        .collect();
    let supervisor = state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .clone();
    Some(ServerScene {
        data_dir: inputs.data_directory,
        launch: app
            .try_state::<AgentChatState>()
            .map(|chat| chat.launch())
            .unwrap_or_default(),
        attached,
        router: state.chat_router.get().cloned(),
        supervisor,
        database: Some(inputs.database),
    })
}

/// What the page may show about the saved connection.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionView {
    pub(crate) server_version: String,
    pub(crate) protocol: u32,
    pub(crate) expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceStatus {
    kind: ServerMode,
    environment_id: Option<String>,
    status: ChatHostStatus,
    connection: Option<ConnectionView>,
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
    pub(crate) environments: Vec<DeviceStatus>,
    pub(crate) default_chat_device: ServerMode,
    pub(crate) default_environment_id: Option<String>,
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
        ConnectRefusal::Blocked(_) => "builtInEnvironment",
        ConnectRefusal::LinkExpiredOrUsed => "linkExpiredOrUsed",
        ConnectRefusal::ExchangeFailed => "exchangeFailed",
        ConnectRefusal::MissingScopes(_) => "missingScopes",
    }
}

impl ServerScene {
    fn built_in_environment(&self) -> Option<String> {
        self.supervisor
            .as_ref()
            .and_then(|host| {
                host.endpoint()
                    .map(|endpoint| endpoint.environment_id().to_owned())
                    .or_else(|| host.config().home_environment_id())
            })
            .or_else(|| ChatHostConfig::existing_home_environment_id(&self.data_dir))
    }

    fn attachments(&self) -> impl DoubleEndedIterator<Item = AttachedConnection> + use<> {
        let reserved = self.built_in_environment();
        saved_connections(&self.data_dir)
            .into_iter()
            .filter(move |connection| {
                reserved.as_deref() != Some(connection.environment_id.as_str())
            })
    }

    pub(crate) fn connection(&self, environment: Option<&str>) -> Option<AttachedConnection> {
        self.attachments()
            .rev()
            .find(|connection| environment.is_none_or(|id| connection.environment_id == id))
    }

    fn device_rows(&self) -> Vec<DeviceStatus> {
        let built_in = self.supervisor.as_ref();
        let environment = self.built_in_environment();
        let mut rows = vec![DeviceStatus {
            kind: ServerMode::BuiltIn,
            environment_id: environment,
            status: built_in.map_or(ChatHostStatus::Off, |host| host.status()),
            connection: None,
        }];
        for connection in self.attachments() {
            let status = self
                .attached
                .get(&connection.environment_id)
                .map(|host| host.status())
                .unwrap_or(ChatHostStatus::Off);
            let environment_id = Some(connection.environment_id.clone());
            rows.push(DeviceStatus {
                kind: ServerMode::Attached,
                environment_id,
                status,
                connection: Some(connection_view(connection)),
            });
        }
        if rows.len() == 1 {
            rows.push(DeviceStatus {
                kind: ServerMode::Attached,
                environment_id: None,
                status: ChatHostStatus::Off,
                connection: None,
            });
        }
        rows
    }

    /// The effective local device shared by Settings and Board operations.
    pub(crate) fn default_chat_device(&self) -> (ServerMode, ChatDeviceDefault) {
        let saved = read_chat_device_default(&self.data_dir);
        let saved_mode = saved
            .as_ref()
            .map_or(ServerMode::BuiltIn, |choice| choice.mode);
        let mut default = saved.unwrap_or_else(|| {
            if self.supervisor.is_none() {
                if let Some(connection) = self.connection(None) {
                    return ChatDeviceDefault {
                        mode: ServerMode::Attached,
                        environment_id: Some(connection.environment_id),
                    };
                }
            }
            ChatDeviceDefault {
                mode: ServerMode::BuiltIn,
                environment_id: None,
            }
        });
        if self.launch.overridden_by.is_some() {
            default.mode = ServerMode::BuiltIn;
        }
        default.environment_id = match default.mode {
            ServerMode::BuiltIn => None,
            ServerMode::Attached => default
                .environment_id
                .or_else(|| self.connection(None).map(|record| record.environment_id)),
        };
        (saved_mode, default)
    }

    pub(crate) fn remember_initial_attached_default(&self) -> std::io::Result<()> {
        if read_chat_device_default(&self.data_dir).is_some() {
            return Ok(());
        }
        let (_, default) = self.default_chat_device();
        if default.mode != ServerMode::Attached {
            return Ok(());
        }
        write_chat_device_default(&self.data_dir, &default)?;
        if let Some(router) = &self.router {
            router.set_default(default.mode, default.environment_id);
        }
        Ok(())
    }

    pub(crate) async fn read(&self) -> ChatServerState {
        let rows = self.device_rows();
        let (saved_mode, default) = self.default_chat_device();
        let effective_mode = default.mode;
        let attached_default = default.environment_id;
        let selected = rows.iter().find(|row| {
            row.kind == effective_mode
                && attached_default
                    .as_deref()
                    .is_none_or(|id| row.environment_id.as_deref() == Some(id))
        });
        let environment = selected.and_then(|row| row.environment_id.as_deref());
        let host_status = selected.map_or(ChatHostStatus::Off, |row| row.status.clone());
        let blocking = if let (Some(database), Some(environment)) = (&self.database, environment) {
            blocking_work(
                database,
                Some(environment),
                host_status == ChatHostStatus::Ready,
            )
            .await
            .unwrap_or_default()
        } else {
            BlockingWork::default()
        };
        ChatServerState {
            saved_mode,
            launch_mode: launch_mode_of(effective_mode),
            connection: self.connection(None).map(connection_view),
            host_status,
            blocking,
            overridden_by: self.launch.overridden_by,
            environments: rows,
            default_chat_device: effective_mode,
            default_environment_id: attached_default,
        }
    }

    pub(crate) async fn set_mode(
        &self,
        mode: ServerMode,
        environment: Option<&str>,
    ) -> ServerAnswer {
        let environment_id = match mode {
            ServerMode::Attached => {
                let Some(connection) = self.connection(environment) else {
                    return refusal("notConnected", "Connect to that chat environment first.");
                };
                Some(connection.environment_id)
            }
            ServerMode::BuiltIn => None,
        };
        let default = ChatDeviceDefault {
            mode,
            environment_id,
        };
        if write_chat_device_default(&self.data_dir, &default).is_err() {
            return refusal(
                "storage",
                "Ticketry could not save the default chat device.",
            );
        }
        if self.launch.overridden_by.is_none() {
            if let Some(router) = &self.router {
                router.set_default(mode, default.environment_id);
            }
        }
        ServerAnswer::State(self.read().await)
    }

    pub(crate) async fn connect(&self, link: &str) -> Result<AttachedConnection, ServerAnswer> {
        let built_in_environment = self.built_in_environment();
        let signed_in = match connect(link, |environment| async move {
            if built_in_environment.as_deref() == Some(environment.as_str()) {
                Err("That pairing link points to Ticketry's built-in chat device.".to_owned())
            } else {
                Ok(())
            }
        })
        .await
        {
            Ok(signed_in) => signed_in,
            Err(refused) => return Err(refusal(connect_code(&refused), refused.to_string())),
        };
        if signed_in.save(&self.data_dir).is_err() {
            return Err(refusal("storage", "Ticketry could not save the sign-in."));
        }
        Ok(signed_in.connection().clone())
    }

    pub(crate) async fn disconnect(&self, environment: Option<&str>) -> ServerAnswer {
        if environment.is_none() && self.attachments().take(2).count() > 1 {
            return refusal(
                "environmentRequired",
                "Choose which chat environment to disconnect.",
            );
        }
        let Some(connection) = self.connection(environment) else {
            return refusal(
                "notConnected",
                "That chat environment is already disconnected.",
            );
        };
        let id = &connection.environment_id;
        if let Some(router) = &self.router {
            router.drain_attached(id, true);
        }
        let answer = self.disconnect_counted(id).await;
        if let Some(router) = &self.router {
            if matches!(&answer, ServerAnswer::Disconnected { .. }) {
                router.remove_attached(id);
            }
            router.drain_attached(id, false);
        }
        answer
    }

    async fn disconnect_counted(&self, environment: &str) -> ServerAnswer {
        let Some(database) = &self.database else {
            return refusal("storage", "Ticketry could not read its chat runs.");
        };
        // Serialize with any preparation that already took this route. New
        // preparations refuse while the route is drained.
        let Ok(transaction) = database
            .begin_with_options(TransactionOptions {
                sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                ..Default::default()
            })
            .await
        else {
            return refusal("storage", "Ticketry could not read its chat runs.");
        };
        let host = self.attached.get(environment).map(Arc::as_ref);
        let readiness = host.is_some_and(|host| host.status() == ChatHostStatus::Ready);
        let blocking = blocking_work(&transaction, Some(environment), readiness).await;
        if transaction.commit().await.is_err() {
            return refusal("storage", "Ticketry could not read its chat runs.");
        }
        match blocking {
            Ok(blocking) if blocking.blocks() => return work_blocks(blocking),
            Err(_) => return refusal("storage", "Ticketry could not read its chat runs."),
            _ => {}
        }
        match disconnect_attached_environment(&self.data_dir, environment, host).await {
            Ok(done) => ServerAnswer::Disconnected {
                server: self.read().await,
                removed_run_servers: done.removed_run_servers,
            },
            Err(_) => refusal("storage", "Ticketry could not remove the saved sign-in."),
        }
    }

    pub(crate) async fn check(&self, environment: Option<&str>) -> ServerAnswer {
        match environment {
            Some(id) => match self.attached.get(id) {
                Some(host) => host.check_now(),
                None => return refusal("notConnected", "That chat environment is disconnected."),
            },
            None => match &self.supervisor {
                Some(host) => host.restart(),
                None => return refusal("notStarted", "The built-in chat host has not started."),
            },
        }
        ServerAnswer::State(self.read().await)
    }
}

fn connection_view(connection: AttachedConnection) -> ConnectionView {
    ConnectionView {
        server_version: connection.server_version,
        protocol: connection.protocol,
        expires_at: connection.expires_at,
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
