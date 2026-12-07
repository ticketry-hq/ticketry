//! Managed state for chat web views: the development endpoint read once per
//! launch, the view registry, the guard's wake signal and the map from native
//! view pointers to labels that the chord bridge reads.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use ticketry_chat_host::DevEndpoint;
use tokio::sync::Notify;

use super::views::ChatViews;

/// Chat is offered only where a chat view gets its own data store; elsewhere
/// T3's page would share cookies and storage with Ticketry's own page.
fn admit_endpoint<T>(endpoint: Option<T>, separate_data_store: bool) -> Option<T> {
    if endpoint.is_some() && !separate_data_store {
        eprintln!("[agent-chat] development endpoint ignored: chat views need macOS 14 or later");
        return None;
    }
    endpoint
}

pub(crate) struct AgentChatState {
    endpoint: Option<Arc<DevEndpoint>>,
    views: Mutex<ChatViews>,
    pub(crate) wake: Arc<Notify>,
    guard_started: AtomicBool,
    native_views: Mutex<HashMap<usize, String>>,
}

impl AgentChatState {
    /// Reads `TICKETRY_AGENT_CHAT_DEV`. A missing variable turns chat off for
    /// this launch; a bad file is reported once by path and reason, never contents.
    pub(crate) fn from_environment() -> Self {
        let endpoint = match DevEndpoint::from_environment() {
            Ok(endpoint) => endpoint.map(Arc::new),
            Err(error) => {
                eprintln!("[agent-chat] development endpoint ignored: {error}");
                None
            }
        };
        let endpoint = admit_endpoint(endpoint, super::key_monitor::data_store_supported());
        if endpoint.is_some() {
            eprintln!("[agent-chat] development endpoint configured");
        }
        Self::with_endpoint(endpoint)
    }

    /// No endpoint: chat is off.
    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self::with_endpoint(None)
    }

    pub(crate) fn with_endpoint(endpoint: Option<Arc<DevEndpoint>>) -> Self {
        Self {
            endpoint,
            views: Mutex::new(ChatViews::default()),
            wake: Arc::new(Notify::new()),
            guard_started: AtomicBool::new(false),
            native_views: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn endpoint(&self) -> Option<Arc<DevEndpoint>> {
        self.endpoint.clone()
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
    use super::admit_endpoint;

    #[test]
    fn without_a_separate_data_store_chat_is_off() {
        assert_eq!(admit_endpoint(Some(1), false), None);
        assert_eq!(admit_endpoint(Some(1), true), Some(1));
        assert_eq!(admit_endpoint(None::<u8>, true), None);
    }
}
