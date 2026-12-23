//! The ticket half of the fake T3: `server.getSettings` and the
//! `mcpServers` part of `server.updateSettings` (sensitive values come back
//! blank, as t3@0.1.14 answered in the Phase 3 probe), `thread.create`
//! (the same command id answers the same sequence) and
//! `thread.tool-overrides.set`, with switches for refusals, lost replies and
//! a hook run when a server is registered. Also the fixture's ticket launch,
//! over a grant store that can be made to fail.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::{json, Map, Value};
use ticketry_launch::{ChatStartRequest, ChatTicket, RunHostError};
use ticketry_runs::{PreparedLaunch, RunAuthority, RunsPersistenceError};

use super::{ChatAnswer, ChatFake, ChatFixture};
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::run_grant::TicketRunAuthority;
use crate::run_servers::GET_SETTINGS;
use crate::settings_patch::UPDATE_SETTINGS;

type Hook = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(crate) struct TicketFake {
    /// T3's `mcpServers` setting, as registered.
    pub(crate) servers: Mutex<Map<String, Value>>,
    pub(crate) registers: AtomicUsize,
    pub(crate) removes: AtomicUsize,
    pub(crate) creates: AtomicUsize,
    pub(crate) overrides: Mutex<Vec<Value>>,
    pub(crate) drop_register_reply: AtomicBool,
    pub(crate) drop_create_reply: AtomicBool,
    pub(crate) refuse_remove: AtomicBool,
    /// Refuses every registration, counted in `register_refusals`.
    pub(crate) refuse_register: AtomicBool,
    pub(crate) register_refusals: AtomicUsize,
    /// Run once, after the next registration is applied.
    pub(crate) on_register: Mutex<Option<Hook>>,
    /// Further settings T3 answers, such as its provider accounts.
    pub(crate) providers: Mutex<Value>,
    create_sequences: Mutex<HashMap<String, usize>>,
}

impl TicketFake {
    pub(crate) fn answer(&self, chat: &ChatFake, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        match (tag, payload["type"].as_str()) {
            (GET_SETTINGS, _) => Some(ChatAnswer::Reply(self.settings())),
            (UPDATE_SETTINGS, _) => self.update(payload),
            (DISPATCH_COMMAND, Some("thread.create")) => Some(self.create(chat, payload)),
            (DISPATCH_COMMAND, Some("thread.tool-overrides.set")) => {
                Some(self.set_override(chat, payload))
            }
            _ => None,
        }
    }

    /// The setting as T3 answers it: sensitive values redacted.
    fn settings(&self) -> Value {
        let mut servers = self.servers.lock().unwrap().clone();
        for server in servers.values_mut() {
            if let Some(env) = server["transport"]["env"].as_array_mut() {
                for entry in env {
                    entry["value"] = json!("");
                    entry["valueRedacted"] = json!(true);
                }
            }
        }
        let mut settings = json!({"mcpServers": servers});
        if let Some(providers) = self.providers.lock().unwrap().as_object() {
            settings.as_object_mut().unwrap().extend(providers.clone());
        }
        settings
    }

    fn update(&self, payload: &Value) -> Option<ChatAnswer> {
        let patch = payload["patch"]["mcpServers"].as_object()?;
        let mut registered = false;
        {
            let mut servers = self.servers.lock().unwrap();
            for (name, server) in patch {
                if server.is_null() {
                    if self.refuse_remove.load(Ordering::SeqCst) {
                        return Some(ChatAnswer::Refuse("Settings are locked.".into()));
                    }
                    servers.remove(name);
                    self.removes.fetch_add(1, Ordering::SeqCst);
                } else if self.refuse_register.load(Ordering::SeqCst) {
                    self.register_refusals.fetch_add(1, Ordering::SeqCst);
                    return Some(ChatAnswer::Refuse("The server is not allowed.".into()));
                } else {
                    servers.insert(name.clone(), server.clone());
                    self.registers.fetch_add(1, Ordering::SeqCst);
                    registered = true;
                }
            }
        }
        if registered {
            if let Some(hook) = self.on_register.lock().unwrap().take() {
                hook();
            }
            if self.drop_register_reply.load(Ordering::SeqCst) {
                return Some(ChatAnswer::Drop);
            }
        }
        Some(ChatAnswer::Reply(self.settings()))
    }

    fn create(&self, chat: &ChatFake, payload: &Value) -> ChatAnswer {
        self.creates.fetch_add(1, Ordering::SeqCst);
        let command_id = payload["commandId"].as_str().unwrap_or_default().to_owned();
        if let Some(sequence) = self.create_sequences.lock().unwrap().get(&command_id) {
            return ChatAnswer::Reply(json!({"sequence": sequence}));
        }
        let thread_id = payload["threadId"].as_str().unwrap_or_default().to_owned();
        {
            let mut threads = chat.threads.lock().unwrap();
            if threads.contains_key(&thread_id) {
                return ChatAnswer::Refuse("Thread already exists.".into());
            }
            threads.insert(
                thread_id.clone(),
                json!({
                    "thread": {"id": thread_id, "worktreePath": payload["worktreePath"],
                               "branch": payload["branch"], "title": payload["title"],
                               "toolOverrides": payload["toolOverrides"],
                               "createdAt": "2026-12-07T10:00:00.000Z"},
                    "runs": [],
                    "messages": [],
                }),
            );
        }
        let sequence = chat.next_sequence();
        self.create_sequences
            .lock()
            .unwrap()
            .insert(command_id, sequence);
        if self.drop_create_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"sequence": sequence}))
    }

    fn set_override(&self, chat: &ChatFake, payload: &Value) -> ChatAnswer {
        let thread_id = payload["threadId"].as_str().unwrap_or_default();
        if !chat.threads.lock().unwrap().contains_key(thread_id) {
            return ChatAnswer::Refuse("Thread not found.".into());
        }
        self.overrides.lock().unwrap().push(payload.clone());
        ChatAnswer::Reply(json!({"sequence": chat.next_sequence()}))
    }
}

impl ChatFixture {
    /// The effect's state and last error code.
    pub(crate) async fn effect_outcome(&self, effect: &str) -> (String, Option<String>) {
        let state = self
            .text(&format!(
                "SELECT state FROM runs_launch_effects WHERE effect_id = '{effect}'"
            ))
            .await
            .unwrap();
        let code = self
            .text(&format!(
                "SELECT last_error_code FROM runs_launch_effects WHERE effect_id = '{effect}'"
            ))
            .await;
        (state, code)
    }

    /// A fixture whose host takes ticket launches: a ticket authority over
    /// the store, and run-server names reconciled.
    pub(crate) async fn start_ticketed() -> Self {
        Self::ticketed(RunAuthority::new).await
    }

    /// As `start_ticketed`, with grants persisted in `grants`, so a test can
    /// make the authority's store fail by making the folder read-only.
    pub(crate) async fn start_ticketed_in(grants: &std::path::Path) -> Self {
        let grants = grants.to_owned();
        Self::ticketed(move |database| RunAuthority::persistent(database, &grants).unwrap()).await
    }

    async fn ticketed(authority: impl FnOnce(sea_orm::DatabaseConnection) -> RunAuthority) -> Self {
        let fixture = Self::start_with(|database| {
            Some(TicketRunAuthority {
                run_authority: authority(database),
                operations: vec!["get_work_item".into()],
                hook_runner: "/opt/ticketry/ticketry-hook".into(),
                data_directory: "/data".into(),
            })
        })
        .await;
        fixture.host.names.set();
        fixture
    }

    /// Makes the grant folder read-only (`true`) or writable again.
    pub(crate) fn lock_grants(grants: &std::path::Path, locked: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if locked { 0o500 } else { 0o700 };
        std::fs::set_permissions(grants, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// T3 loses every thread and what it remembered of their creation, as a
    /// reset T3 home would.
    pub(crate) fn forget_threads(&self) {
        self.chat.threads.lock().unwrap().clear();
        self.chat.ticket.create_sequences.lock().unwrap().clear();
    }

    pub(crate) async fn prepare_ticket(
        &self,
        client_request: &str,
    ) -> Result<PreparedLaunch, RunsPersistenceError> {
        self.prepare_scoped(client_request, "Implement this Story.", "task")
            .await
    }

    pub(crate) fn ticket_start(&self, prepared: &PreparedLaunch) -> ChatStartRequest {
        let effect = &prepared.effect;
        ChatStartRequest {
            agent_run_id: effect.agent_run_id.clone(),
            effect_id: effect.effect_id.clone(),
            lease_owner: "launch-owner".into(),
            project_id: crate::test_store::PROJECT.into(),
            worktree_path: self.folder(),
            provider: "claude".into(),
            model: None,
            prompt: "Implement this Story.".into(),
            ticket: Some(ChatTicket {
                key: "CODING-7".into(),
                state_name: "In Progress".into(),
                branch: "ticketry-7".into(),
                reasoning: Some("high".into()),
                account: None,
                repository_root: self.folder(),
            }),
        }
    }

    /// Claims and starts a prepared ticket launch.
    pub(crate) async fn launch_ticket(
        &self,
        prepared: &PreparedLaunch,
    ) -> Result<(), RunHostError> {
        self.claim(prepared).await;
        ticketry_launch::RunHost::start(&*self.host, self.ticket_start(prepared)).await
    }

    /// The `(tag, type)` of every request T3 received, in order.
    pub(crate) fn sent(&self) -> Vec<String> {
        self.server
            .state
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|(tag, payload)| match payload["type"].as_str() {
                Some(kind) => kind.to_owned(),
                None => tag.clone(),
            })
            .collect()
    }
}
