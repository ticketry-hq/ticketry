//! Per-run routing through the environment recorded when preparation
//! committed. Every connected environment keeps its own host and watcher.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sea_orm::{ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter};
use ticketry_entities::agent_run;
use ticketry_launch::{
    ChatStartRequest, ConversationRead, Delivery, PersonAnswer, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, RunHostKind, RunsPersistenceError,
    RunsPersistenceErrorCode, work_item_id_forms,
};

use crate::launch_send::storage;
use crate::{ChatEndpoint, ChatRunHost, ServerMode, SupervisedEndpoint};

#[derive(Default)]
struct Connections {
    built_in: Option<Arc<ChatRunHost>>,
    attached: BTreeMap<String, AttachedRoute>,
    built_in_identity: Option<String>,
    preference: Option<(ServerMode, Option<String>)>,
    draining: BTreeSet<String>,
}

struct AttachedRoute {
    host: Arc<ChatRunHost>,
    connected_at: DateTime<Utc>,
}

impl Connections {
    fn latest_attachment(&self) -> Option<Arc<ChatRunHost>> {
        self.attached
            .iter()
            .max_by_key(|(id, route)| (route.connected_at, *id))
            .map(|(_, route)| route.host.clone())
    }

    fn built_in_claims(&self, environment: &str) -> bool {
        self.built_in_identity.as_deref() == Some(environment)
            || self
                .built_in
                .as_ref()
                .and_then(|host| host.access.endpoint())
                .is_some_and(|endpoint| endpoint.environment_id() == environment)
    }
}

/// Shares one dispatch interface with launch, recovery, and MCP callers.
/// New launches follow the current preference. Existing runs always resolve
/// through their recorded environment, including across a preference change.
pub struct EnvironmentRouter {
    database: DatabaseConnection,
    connections: RwLock<Connections>,
}

impl EnvironmentRouter {
    pub fn new(database: DatabaseConnection) -> Arc<Self> {
        Arc::new(Self {
            database,
            connections: RwLock::new(Connections::default()),
        })
    }

    pub fn install_built_in(&self, host: Arc<ChatRunHost>) {
        let identity = host.access.built_in_environment();
        let mut connections = self.connections.write().unwrap();
        connections.built_in_identity = identity;
        connections.built_in = Some(host);
    }

    /// Register one attachment. The built-in identity is reserved even when
    /// its supervisor is restarting.
    pub fn install_attached(
        &self,
        environment: String,
        connected_at: DateTime<Utc>,
        host: Arc<ChatRunHost>,
    ) -> bool {
        let mut connections = self.connections.write().unwrap();
        if connections.built_in_claims(&environment) {
            return false;
        }
        connections
            .attached
            .insert(environment, AttachedRoute { host, connected_at });
        true
    }

    pub fn note_attached_sign_in(&self, environment: &str, connected_at: DateTime<Utc>) {
        if let Some(route) = self
            .connections
            .write()
            .unwrap()
            .attached
            .get_mut(environment)
        {
            route.connected_at = connected_at;
        }
    }

    pub fn remove_attached(&self, environment: &str) {
        self.connections
            .write()
            .unwrap()
            .attached
            .remove(environment);
    }

    /// Block new work during a counted disconnect without blocking cleanup.
    pub fn drain_attached(&self, environment: &str, draining: bool) {
        let mut connections = self.connections.write().unwrap();
        if draining {
            connections.draining.insert(environment.to_owned());
        } else {
            connections.draining.remove(environment);
        }
    }

    pub fn default_endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        self.launch_host(None)?.access.endpoint()
    }

    /// Set the Mac-local default for future preparations.
    pub fn set_default(&self, mode: ServerMode, environment: Option<String>) {
        self.connections.write().unwrap().preference = Some((mode, environment));
    }

    fn preferred(&self) -> Option<Arc<ChatRunHost>> {
        let connections = self.connections.read().unwrap();
        match &connections.preference {
            Some((ServerMode::BuiltIn, _)) => connections.built_in.clone(),
            Some((ServerMode::Attached, Some(id))) => {
                connections.attached.get(id).map(|route| route.host.clone())
            }
            Some((ServerMode::Attached, None)) => connections.latest_attachment(),
            None => connections
                .built_in
                .clone()
                .or_else(|| connections.latest_attachment()),
        }
    }

    fn exact(&self, environment: &str) -> Option<Arc<ChatRunHost>> {
        let connections = self.connections.read().unwrap();
        let matches = |host: &Arc<ChatRunHost>| {
            host.access
                .endpoint()
                .is_some_and(|endpoint| endpoint.environment_id() == environment)
        };
        if let Some(attached) = connections.attached.get(environment) {
            if connections.built_in_claims(environment) {
                return None;
            }
            if matches(&attached.host) {
                return Some(attached.host.clone());
            }
        }
        connections
            .built_in
            .as_ref()
            .filter(|host| matches(host))
            .cloned()
    }

    fn launch_host(&self, environment: Option<&str>) -> Option<Arc<ChatRunHost>> {
        let host = match environment {
            Some(id) => self.exact(id),
            None => self.preferred(),
        }?;
        let endpoint = host.access.endpoint()?;
        let connections = self.connections.read().unwrap();
        if connections.draining.contains(endpoint.environment_id()) {
            return None;
        }
        drop(connections);
        self.exact(endpoint.environment_id())
            .filter(|routed| Arc::ptr_eq(routed, &host))
    }

    /// A chat view uses the endpoint of the run's persisted environment.
    pub async fn endpoint_for_run(
        &self,
        id: &str,
    ) -> Result<Arc<SupervisedEndpoint>, RunHostError> {
        let host = self.run_host(id).await?;
        host.checked_endpoint().await
    }

    /// Resolve an already-bound view without rereading the run's database row.
    /// Call only for network operations, immediately ahead of sending credentials.
    pub async fn endpoint_for_environment(
        &self,
        environment: &str,
    ) -> Result<Arc<SupervisedEndpoint>, RunHostError> {
        self.exact(environment)
            .ok_or(RunHostError::Unavailable)?
            .checked_endpoint()
            .await
    }

    async fn run_host(&self, id: &str) -> Result<Arc<ChatRunHost>, RunHostError> {
        let run = agent_run::Entity::find_by_id(id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str())
            .ok_or(RunHostError::Unsupported)?;
        let environment = run.t3_environment_id.ok_or(RunHostError::Unavailable)?;
        self.exact(&environment).ok_or(RunHostError::Unavailable)
    }
}

#[async_trait]
impl LaunchPreparationParticipant for EnvironmentRouter {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if reused {
            if let Some(expected) = intent.chat_environment_id.as_deref() {
                let actual = agent_run::Entity::find_by_id(&intent.agent_run_id)
                    .one(transaction)
                    .await
                    .map_err(|error| {
                        RunsPersistenceError::new(
                            RunsPersistenceErrorCode::Storage,
                            error.to_string(),
                        )
                    })?
                    .and_then(|run| run.t3_environment_id);
                if actual.as_deref() != Some(expected) {
                    return Err(RunsPersistenceError::new(
                        RunsPersistenceErrorCode::InvalidLaunchIntent,
                        "The existing chat belongs to another environment.".to_owned(),
                    ));
                }
            }
            return Ok(());
        }
        let host = self
            .launch_host(intent.chat_environment_id.as_deref())
            .filter(|host| {
                if intent.scope == "task" {
                    host.accepts_ticket_launches()
                } else {
                    host.is_ready()
                }
            })
            .ok_or_else(|| {
                RunsPersistenceError::new(
                    RunsPersistenceErrorCode::ChatHostUnavailable,
                    "The selected chat environment is offline.".to_owned(),
                )
            })?;
        host.preparation_participant()
            .map_err(|error| {
                RunsPersistenceError::new(
                    RunsPersistenceErrorCode::ChatHostUnavailable,
                    error.to_string(),
                )
            })?
            .prepare_in(transaction, intent, reused)
            .await
    }
}

#[async_trait]
impl RunHost for EnvironmentRouter {
    fn is_ready(&self) -> bool {
        let connections = self.connections.read().unwrap();
        connections
            .built_in
            .iter()
            .chain(connections.attached.values().map(|route| &route.host))
            .any(|host| host.is_ready())
    }

    fn accepts_environment(&self, environment: Option<&str>, for_ticket: bool) -> bool {
        self.launch_host(environment).is_some_and(|host| {
            if for_ticket {
                host.accepts_ticket_launches()
            } else {
                host.is_ready()
            }
        })
    }

    fn accepts_ticket_launches(&self) -> bool {
        self.launch_host(None)
            .is_some_and(|host| host.accepts_ticket_launches())
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.run_host(&request.agent_run_id)
            .await?
            .start(request)
            .await
    }

    async fn end_and_confirm(&self, id: &str) -> Result<(), RunHostError> {
        self.run_host(id).await?.end_and_confirm(id).await
    }

    async fn live_runs(&self, work_item: &str) -> Result<Vec<String>, RunHostError> {
        // An offline environment still owns its runs. Keep their identities
        // visible to workflow checks so they cannot be mistaken for ended.
        Ok(agent_run::Entity::find()
            .filter(agent_run::Column::IssueId.is_in(work_item_id_forms(work_item)))
            .filter(agent_run::Column::Host.eq(RunHostKind::T3Thread.as_str()))
            .filter(agent_run::Column::EndedAt.is_null())
            .all(&self.database)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|run| run.id)
            .collect())
    }

    async fn standing(&self, id: &str) -> Result<RunStanding, RunHostError> {
        match self.run_host(id).await {
            Ok(host) => host.standing(id).await,
            Err(RunHostError::Unavailable) => Ok(RunStanding::Unknown),
            Err(error) => Err(error),
        }
    }

    async fn deliver(&self, id: &str, text: &str, key: &str) -> Result<Delivery, RunHostError> {
        self.run_host(id).await?.deliver(id, text, key).await
    }

    async fn conversation(
        &self,
        id: &str,
        after: Option<i64>,
    ) -> Result<ConversationRead, RunHostError> {
        self.run_host(id).await?.conversation(id, after).await
    }

    async fn chat_name(&self, id: &str) -> Result<Option<String>, RunHostError> {
        self.run_host(id).await?.chat_name(id).await
    }

    async fn reply(&self, id: &str, text: &str, key: &str) -> Result<Delivery, RunHostError> {
        self.run_host(id).await?.reply(id, text, key).await
    }

    async fn answer(
        &self,
        id: &str,
        request_id: &str,
        answer: PersonAnswer,
        key: &str,
    ) -> Result<(), RunHostError> {
        self.run_host(id)
            .await?
            .answer(id, request_id, answer, key)
            .await
    }
}

#[cfg(test)]
#[path = "environment_router_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "environment_router_person_tests.rs"]
mod person_tests;
