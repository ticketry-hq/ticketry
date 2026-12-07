//! Managed state for chat web views: the chat endpoint source chosen once per
//! launch, the view registry, the guard's wake signal and the map from native
//! view pointers to labels that the chord bridge reads.
//!
//! The source is the supervised host whenever one is configured
//! (`TICKETRY_T3_EXECUTABLE` set), even while it is not Ready; the Phase 1
//! development file (`TICKETRY_AGENT_CHAT_DEV`) is used only when no supervised
//! host is configured. There is no runtime fallback between the two.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use ticketry_chat_host::{ChatEndpoint, ChatHostSupervisor, DevEndpoint};

use crate::desktop::environment::CHAT_HOST_EXECUTABLE_ENV;
use tokio::sync::Notify;

use super::views::ChatViews;

/// Where this launch's chat views get their endpoint.
pub(crate) enum ChatEndpointSource {
    /// The supervised sidecar; attached once the desktop runtime starts it.
    Supervised(OnceLock<Arc<ChatHostSupervisor>>),
    DevFile(Arc<DevEndpoint>),
}

/// The pure choice: supervised when configured, else the dev file, else none.
fn choose_source<T>(supervised_configured: bool, dev: Option<T>) -> Option<Result<(), T>> {
    if supervised_configured {
        if dev.is_some() {
            eprintln!(
                "[agent-chat] development endpoint ignored: the supervised chat host is configured"
            );
        }
        return Some(Ok(()));
    }
    dev.map(Err)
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
    views: Mutex<ChatViews>,
    pub(crate) wake: Arc<Notify>,
    guard_started: AtomicBool,
    native_views: Mutex<HashMap<usize, String>>,
}

impl AgentChatState {
    /// Chooses the source once. A bad development file is reported once by
    /// path and reason, never contents.
    pub(crate) fn from_environment() -> Self {
        let supervised = std::env::var_os(CHAT_HOST_EXECUTABLE_ENV).is_some_and(|v| !v.is_empty());
        let dev = if supervised {
            None
        } else {
            match DevEndpoint::from_environment() {
                Ok(endpoint) => endpoint.map(Arc::new),
                Err(error) => {
                    eprintln!("[agent-chat] development endpoint ignored: {error}");
                    None
                }
            }
        };
        let source = choose_source(supervised, dev).map(|choice| match choice {
            Ok(()) => ChatEndpointSource::Supervised(OnceLock::new()),
            Err(dev) => ChatEndpointSource::DevFile(dev),
        });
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
        Self::with_source(source)
    }

    /// No endpoint: chat is off.
    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self::with_source(None)
    }

    pub(crate) fn with_source(source: Option<ChatEndpointSource>) -> Self {
        Self {
            source,
            views: Mutex::new(ChatViews::default()),
            wake: Arc::new(Notify::new()),
            guard_started: AtomicBool::new(false),
            native_views: Mutex::new(HashMap::new()),
        }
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
            ChatEndpointSource::Supervised(slot) => slot
                .get()?
                .endpoint()
                .map(|endpoint| endpoint as Arc<dyn ChatEndpoint>),
            ChatEndpointSource::DevFile(endpoint) => Some(endpoint.clone()),
        }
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
    use super::{admit_endpoint, choose_source};

    #[test]
    fn the_supervised_host_wins_whenever_it_is_configured() {
        assert_eq!(choose_source(true, Some("dev")), Some(Ok(())));
        assert_eq!(choose_source(true, None::<&str>), Some(Ok(())));
        assert_eq!(choose_source(false, Some("dev")), Some(Err("dev")));
        assert_eq!(choose_source(false, None::<&str>), None);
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
