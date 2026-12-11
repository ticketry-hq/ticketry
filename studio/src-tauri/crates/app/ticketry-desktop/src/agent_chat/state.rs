//! Managed state for chat web views: the chat endpoint source chosen once per
//! launch, the view registry, the guard's wake signal and the map from native
//! view pointers to labels that the chord bridge reads.
//!
//! The source follows the host's own order (D-41): the supervised host for an
//! override (`TICKETRY_T3_EXECUTABLE`) or an installed release, the Phase 1
//! development file (`TICKETRY_AGENT_CHAT_DEV`) only when neither is there,
//! and otherwise the supervised host with no supervisor yet, which a later
//! install attaches. There is no runtime fallback between the two.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use ticketry_chat_host::{
    ChatEndpoint, ChatHostExecutable, ChatHostSupervisor, DevEndpoint, EnvironmentRouter,
};
use tokio::sync::Notify;

use super::views::ChatViews;
use crate::desktop::attached_chat_host::LaunchChoice;

/// Where this launch's chat views get their endpoint.
pub(crate) enum ChatEndpointSource {
    /// The supervised sidecar; attached once the desktop runtime starts it.
    Supervised(OnceLock<Arc<ChatHostSupervisor>>),
    DevFile(Arc<DevEndpoint>),
}

/// Which source a resolved executable gives the views.
#[derive(Debug, PartialEq, Eq)]
enum SourceChoice {
    Supervised,
    DevFile,
}

/// The pure choice: the development file only when the host resolves to it.
fn choose_source(executable: &ChatHostExecutable) -> SourceChoice {
    match executable {
        ChatHostExecutable::DevelopmentFile(_) => SourceChoice::DevFile,
        _ => SourceChoice::Supervised,
    }
}

/// Chat is offered only where a chat view gets its own data store; elsewhere
/// T3's page would share cookies and storage with Ticketry's own page.
fn admit_endpoint<T>(endpoint: Option<T>, separate_data_store: bool) -> Option<T> {
    if endpoint.is_some() && !separate_data_store {
        eprintln!("[agent-chat] chat endpoint ignored: chat views need macOS 14 or later");
        return None;
    }
    endpoint
}

pub(crate) struct AgentChatState {
    source: Option<ChatEndpointSource>,
    launch: LaunchChoice,
    store_namespace: uuid::Uuid,
    router: OnceLock<Arc<EnvironmentRouter>>,
    views: Mutex<ChatViews>,
    pub(crate) wake: Arc<Notify>,
    guard_started: AtomicBool,
    native_views: Mutex<HashMap<usize, String>>,
    /// The main page's WKWebView, the coordinate space chat frames map into.
    main_view: OnceLock<usize>,
}

impl AgentChatState {
    /// Chooses the source once for `data_directory`. A bad development file
    /// is reported once by path and reason, never contents.
    /// The launch mode is read here, once per launch (plan S5).
    pub(crate) fn for_data_directory(data_directory: &Path) -> Self {
        let launch = LaunchChoice::read(data_directory);
        let source = match choose_source(&ChatHostExecutable::resolve(data_directory)) {
            SourceChoice::Supervised => Some(ChatEndpointSource::Supervised(OnceLock::new())),
            SourceChoice::DevFile => match DevEndpoint::from_environment() {
                Ok(endpoint) => endpoint.map(|e| ChatEndpointSource::DevFile(Arc::new(e))),
                Err(error) => {
                    eprintln!("[agent-chat] development endpoint ignored: {error}");
                    None
                }
            },
        };
        let source = admit_endpoint(source, super::key_monitor::data_store_supported());
        match &source {
            Some(ChatEndpointSource::Supervised(_)) => {
                eprintln!("[agent-chat] chat endpoint: supervised host");
            }
            Some(ChatEndpointSource::DevFile(_)) => {
                eprintln!("[agent-chat] chat endpoint: development file");
            }
            None => {}
        }
        Self {
            launch,
            store_namespace: super::store::chat_store_namespace(data_directory),
            ..Self::with_source(source)
        }
    }

    /// No endpoint: chat is off.
    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self::with_source(None)
    }

    pub(crate) fn with_source(source: Option<ChatEndpointSource>) -> Self {
        Self {
            source,
            launch: LaunchChoice::default(),
            store_namespace: super::store::chat_store_namespace(Path::new("")),
            router: OnceLock::new(),
            views: Mutex::new(ChatViews::default()),
            wake: Arc::new(Notify::new()),
            guard_started: AtomicBool::new(false),
            native_views: Mutex::new(HashMap::new()),
            main_view: OnceLock::new(),
        }
    }

    pub(crate) fn main_native_view(&self) -> Option<usize> {
        self.main_view.get().copied()
    }

    /// Keeps the first pointer remembered and returns it.
    pub(crate) fn remember_main_native_view(&self, pointer: usize) -> usize {
        *self.main_view.get_or_init(|| pointer)
    }

    pub(crate) fn launch(&self) -> LaunchChoice {
        self.launch
    }

    pub(crate) fn supports_chat_views(&self) -> bool {
        self.source.is_some()
    }

    pub(crate) fn attach_router(&self, router: Arc<EnvironmentRouter>) {
        let _ = self.router.set(router);
    }

    /// True when this launch's chat views use the supervised host.
    pub(crate) fn uses_supervised_host(&self) -> bool {
        matches!(self.source, Some(ChatEndpointSource::Supervised(_)))
    }

    /// Hands the started supervisor to the views. Ignored unless the source is
    /// the supervised host, and after the first call.
    pub(crate) fn attach_supervisor(&self, supervisor: Arc<ChatHostSupervisor>) {
        if let Some(ChatEndpointSource::Supervised(slot)) = &self.source {
            let _ = slot.set(supervisor);
        }
    }

    /// The endpoint now: the supervised host only while it is Ready.
    pub(crate) fn endpoint(&self) -> Option<Arc<dyn ChatEndpoint>> {
        match self.source.as_ref()? {
            ChatEndpointSource::Supervised(_) if self.router.get().is_some() => self
                .router
                .get()?
                .default_endpoint()
                .map(|endpoint| endpoint as Arc<dyn ChatEndpoint>),
            ChatEndpointSource::Supervised(slot) => slot
                .get()?
                .endpoint()
                .map(|endpoint| endpoint as Arc<dyn ChatEndpoint>),
            ChatEndpointSource::DevFile(endpoint) => Some(endpoint.clone()),
        }
    }

    pub(crate) async fn endpoint_for_run(
        &self,
        run_id: &str,
    ) -> Result<Arc<dyn ChatEndpoint>, ticketry_launch::RunHostError> {
        if let Some(ChatEndpointSource::DevFile(endpoint)) = &self.source {
            return Ok(endpoint.clone());
        }
        let router = self
            .router
            .get()
            .ok_or(ticketry_launch::RunHostError::Unavailable)?;
        router
            .endpoint_for_run(run_id)
            .await
            .map(|endpoint| endpoint as Arc<dyn ChatEndpoint>)
    }

    pub(crate) async fn endpoint_for_bound_route(
        &self,
        route: &super::views::BoundRoute,
    ) -> Option<std::sync::Arc<dyn ChatEndpoint>> {
        let endpoint: Arc<dyn ChatEndpoint> = if let Some(remote) = &route.remote {
            remote.endpoint.clone()
        } else {
            match self.source.as_ref()? {
                ChatEndpointSource::DevFile(endpoint) => endpoint.clone(),
                ChatEndpointSource::Supervised(_) => self
                    .router
                    .get()?
                    .endpoint_for_environment(&route.environment_id)
                    .await
                    .ok()?,
            }
        };
        (endpoint.environment_id() == route.environment_id && endpoint.origin() == route.origin)
            .then_some(endpoint)
    }

    pub(crate) fn data_store_identifier(&self, environment: &str) -> [u8; 16] {
        super::store::chat_store_identifier(self.store_namespace, environment)
    }

    pub(crate) fn views(&self) -> MutexGuard<'_, ChatViews> {
        self.views.lock().expect("agent chat views poisoned")
    }

    /// True the first time only: the caller starts the guard task.
    pub(crate) fn claim_guard_start(&self) -> bool {
        !self.guard_started.swap(true, Ordering::AcqRel)
    }

    pub(crate) fn remember_native_view(&self, pointer: usize, label: &str) {
        self.native_views
            .lock()
            .expect("agent chat native views poisoned")
            .insert(pointer, label.to_owned());
    }

    pub(crate) fn forget_native_view(&self, label: &str) -> Option<usize> {
        let mut views = self
            .native_views
            .lock()
            .expect("agent chat native views poisoned");
        let pointer = views
            .iter()
            .find_map(|(pointer, known)| (known == label).then_some(*pointer))?;
        views.remove(&pointer);
        Some(pointer)
    }

    pub(crate) fn label_for_native_view(&self, pointer: usize) -> Option<String> {
        self.native_views
            .lock()
            .expect("agent chat native views poisoned")
            .get(&pointer)
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{admit_endpoint, choose_source, SourceChoice};
    use ticketry_chat_host::ChatHostExecutable;

    #[test]
    fn the_views_follow_the_hosts_source_order() {
        let installed = ChatHostExecutable::Installed {
            dir: PathBuf::from("/d/versions/0.1.14"),
            executable: PathBuf::from("/d/versions/0.1.14/t3"),
        };
        let cases = [
            (
                ChatHostExecutable::Override(PathBuf::from("/x/t3")),
                SourceChoice::Supervised,
            ),
            (installed, SourceChoice::Supervised),
            (
                ChatHostExecutable::DevelopmentFile(PathBuf::from("/x/dev.json")),
                SourceChoice::DevFile,
            ),
            (ChatHostExecutable::NotInstalled, SourceChoice::Supervised),
            (
                ChatHostExecutable::UpdateNeeded {
                    installed_version: "0.1.13".into(),
                },
                SourceChoice::Supervised,
            ),
        ];
        for (executable, expected) in cases {
            assert_eq!(choose_source(&executable), expected, "{executable:?}");
        }
    }

    #[test]
    fn a_supervised_source_without_a_ready_host_has_no_endpoint() {
        let state = super::AgentChatState::with_source(Some(
            super::ChatEndpointSource::Supervised(std::sync::OnceLock::new()),
        ));
        assert!(state.uses_supervised_host());
        assert!(
            state.endpoint().is_none(),
            "no dev fallback while not Ready"
        );
    }

    #[test]
    fn without_a_separate_data_store_chat_is_off() {
        assert_eq!(admit_endpoint(Some(1), false), None);
        assert_eq!(admit_endpoint(Some(1), true), Some(1));
        assert_eq!(admit_endpoint(None::<u8>, true), None);
    }
}
