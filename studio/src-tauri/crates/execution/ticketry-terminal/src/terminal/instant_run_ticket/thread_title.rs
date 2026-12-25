use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_codex_app_server::{CodexAppServerClient, CodexAppServerError, CodexThreadTitles};
use ticketry_entities::{agent_run, launch_effect, launch_material};
use ticketry_launch::{instant_request, provider_contract, ChatHostSlot, Provider};
use ticketry_runs::RunHostKind;
use ticketry_tool_discovery::SupportedTool;
use tokio::sync::broadcast;

/// Reads the name a Codex conversation got by itself: a terminal run's from
/// Codex, a chat run's from the chat host, which owns that thread.
#[derive(Clone)]
pub struct InstantRunTicketTitleService {
    database: DatabaseConnection,
    chat: ChatHostSlot,
    reader: Arc<OnceLock<Arc<dyn CodexThreadTitles>>>,
    restarts: Option<Arc<broadcast::Sender<()>>>,
}

impl InstantRunTicketTitleService {
    pub async fn start(
        database: DatabaseConnection,
        executable: impl AsRef<Path>,
    ) -> Result<Self, CodexAppServerError> {
        let client = CodexAppServerClient::start(executable).await?;
        Ok(Self::with_client(database, client))
    }

    pub fn production(database: DatabaseConnection) -> Self {
        let service = Self::waiting(database);
        let reader = Arc::downgrade(&service.reader);
        let restarts = Arc::downgrade(service.restarts.as_ref().expect("restart sender"));
        tokio::spawn(async move {
            let executable = match tokio::task::spawn_blocking(|| {
                crate::approved_tool_path(SupportedTool::Codex)
            })
            .await
            {
                Ok(Ok(executable)) => executable,
                _ => return,
            };
            let Ok(client) = CodexAppServerClient::start(executable).await else {
                return;
            };
            let client_restarts = client.subscribe_restarts();
            let Some(reader) = reader.upgrade() else {
                return;
            };
            let Some(restarts) = restarts.upgrade() else {
                return;
            };
            if reader.set(Arc::new(client)).is_err() {
                return;
            }
            let _ = restarts.send(());
            drop(reader);
            forward_restarts(client_restarts, restarts).await;
        });
        service
    }

    pub fn new(database: DatabaseConnection, reader: Arc<dyn CodexThreadTitles>) -> Self {
        let slot = OnceLock::new();
        assert!(slot.set(reader).is_ok(), "new title reader slot is empty");
        Self {
            database,
            chat: ChatHostSlot::new(),
            reader: Arc::new(slot),
            restarts: None,
        }
    }

    /// Reads chat runs' names through the host in `chat`.
    pub fn with_chat_host(mut self, chat: ChatHostSlot) -> Self {
        self.chat = chat;
        self
    }

    /// Rename a Codex thread through the one resident app-server this service
    /// already reads titles from. Callers validate their own arguments; this
    /// only reports that the resident capability is missing.
    pub async fn rename_thread(
        &self,
        thread_id: &str,
        name: &str,
    ) -> Result<(), CodexAppServerError> {
        let Some(titles) = self.reader.get() else {
            return Err(CodexAppServerError::unavailable(
                "the codex app-server is not running",
            ));
        };
        titles.set_thread_title(thread_id, name).await
    }

    pub(super) fn subscribe_restarts(&self) -> Option<tokio::sync::broadcast::Receiver<()>> {
        self.restarts.as_ref().map(|restarts| restarts.subscribe())
    }

    pub async fn resolve(&self, agent_run_id: &str) -> Result<Option<String>, sea_orm::DbErr> {
        let Some((material, Some(run))) = launch_material::Entity::find()
            .find_also_related(agent_run::Entity)
            .filter(launch_material::Column::AgentRunId.eq(agent_run_id))
            .filter(agent_run::Column::Agent.eq(provider_contract(Provider::Codex).slug))
            .filter(agent_run::Column::Scope.eq("instant"))
            .filter(agent_run::Column::EndedAt.is_null())
            .one(&self.database)
            .await?
        else {
            return Ok(None);
        };
        if run.conversation_title.is_some() {
            return Ok(None);
        }
        let prompt = material.prompt.as_deref().unwrap_or_default();
        let name = if run.host == RunHostKind::T3Thread.as_str() {
            self.chat_name(&run.id, prompt).await?
        } else {
            self.codex_name(&run)
                .await
                .filter(|name| !repeats_start(name, prompt))
        };
        // A person may have named it while the provider was answering.
        Ok(match name {
            Some(name) if !self.has_manual_title(&run.id).await? => Some(name),
            _ => None,
        })
    }

    async fn codex_name(&self, run: &agent_run::Model) -> Option<String> {
        let thread_id = run.provider_session_id.as_deref()?.trim();
        if thread_id.is_empty() {
            return None;
        }
        let name = self.reader.get()?.read_thread_title(thread_id).await;
        name.ok().flatten().and_then(|name| named(&name))
    }

    async fn chat_name(
        &self,
        agent_run_id: &str,
        prompt: &str,
    ) -> Result<Option<String>, sea_orm::DbErr> {
        let Some(host) = self.chat.host() else {
            return Ok(None);
        };
        let answer = host.chat_name(agent_run_id).await.ok().flatten();
        let Some(name) = answer.and_then(|name| named(&name)) else {
            return Ok(None);
        };
        let policy = launch_effect::Entity::find()
            .filter(launch_effect::Column::AgentRunId.eq(agent_run_id))
            .one(&self.database)
            .await?
            .and_then(|effect| effect.policy_reference);
        // The person's own words come after the instructions of every launch.
        let request = instant_request(prompt, policy.as_deref()).unwrap_or(prompt);
        let repeats = repeats_start(&name, prompt) || repeats_start(&name, request);
        Ok((!repeats).then_some(name))
    }

    async fn has_manual_title(&self, agent_run_id: &str) -> Result<bool, sea_orm::DbErr> {
        let run = agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await?;
        Ok(run.is_none_or(|run| run.conversation_title.is_some()))
    }

    fn waiting(database: DatabaseConnection) -> Self {
        Self {
            database,
            chat: ChatHostSlot::new(),
            reader: Arc::new(OnceLock::new()),
            restarts: Some(Arc::new(broadcast::channel(1).0)),
        }
    }

    fn with_client(database: DatabaseConnection, client: CodexAppServerClient) -> Self {
        let service = Self::waiting(database);
        let client_restarts = client.subscribe_restarts();
        assert!(
            service.reader.set(Arc::new(client)).is_ok(),
            "new title reader slot is empty"
        );
        let restarts = service.restarts.as_ref().expect("restart sender").clone();
        tokio::spawn(forward_restarts(client_restarts, restarts));
        service
    }
}

async fn forward_restarts(mut source: broadcast::Receiver<()>, target: Arc<broadcast::Sender<()>>) {
    loop {
        match source.recv().await {
            Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                let _ = target.send(());
            }
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

fn named(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A thread that only shows how its prompt starts has not been named.
fn repeats_start(name: &str, prompt: &str) -> bool {
    normalize_whitespace(prompt).starts_with(&normalize_whitespace(name))
}

fn normalize_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}
