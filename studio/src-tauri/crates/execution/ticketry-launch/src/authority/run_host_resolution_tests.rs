//! `resolve_ticket_host` over the person's choice, the stored default, and
//! whether a chat host is installed and accepts ticket launches (D-9, D-10).

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::DatabaseTransaction;
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunHostKind, RunsPersistenceError};
use ticketry_settings::InstantLaunchSettings;

use super::resolve_ticket_host;
use crate::run_host::{ChatHostSlot, ChatStartRequest, RunHost, RunHostError};
use crate::run_host_types::{Delivery, RunStanding};
use crate::terminal_session::TerminalLaunchErrorCode;

struct Host {
    accepts: bool,
}

#[async_trait]
impl LaunchPreparationParticipant for Host {
    async fn prepare_in(
        &self,
        _transaction: &DatabaseTransaction,
        _intent: &LaunchIntent,
        _reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for Host {
    fn is_ready(&self) -> bool {
        // Ready but not accepting is the reconcile window (D-30): the
        // resolution must read accepts_ticket_launches, not is_ready.
        true
    }
    fn accepts_ticket_launches(&self) -> bool {
        self.accepts
    }
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _request: ChatStartRequest) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Unknown)
    }
    async fn deliver(&self, _run: &str, _text: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

#[derive(Clone, Copy, Debug)]
enum Slot {
    Empty,
    Expected,
    NotAccepting,
    Accepting,
}

fn slot(kind: Slot) -> ChatHostSlot {
    let slot = ChatHostSlot::new();
    match kind {
        Slot::Empty => {}
        Slot::Expected => slot.expect_host(),
        Slot::NotAccepting => slot.install(Arc::new(Host { accepts: false })),
        Slot::Accepting => slot.install(Arc::new(Host { accepts: true })),
    }
    slot
}

fn setting(default_host: &str) -> InstantLaunchSettings {
    let mut setting = InstantLaunchSettings::default();
    // Written directly so an unreadable stored value can be tested too.
    setting.default_host = default_host.to_owned();
    setting
}

const UNAVAILABLE: &str = "chat_host_unavailable";

#[test]
fn ticket_host_follows_choice_then_default_then_terminal() {
    use RunHostKind::{T3Thread as Chat, Terminal};
    use Slot::{Accepting, Empty, Expected, NotAccepting};
    // (choice, default_host, slot, expected host or refusal code)
    let table: [(Option<RunHostKind>, &str, Slot, Result<RunHostKind, &str>); 18] = [
        // No choice, no host installed: Terminal whatever the default says.
        (None, "terminal", Empty, Ok(Terminal)),
        (None, "t3_thread", Empty, Ok(Terminal)),
        (None, "garbage", Empty, Ok(Terminal)),
        // No choice, a host installed: the default applies.
        (None, "terminal", Accepting, Ok(Terminal)),
        (None, "t3_thread", Accepting, Ok(Chat)),
        (None, "terminal", NotAccepting, Ok(Terminal)),
        (None, "t3_thread", NotAccepting, Err(UNAVAILABLE)),
        // An installed release still being checked: the default applies and
        // Chat waits for the host, never a terminal in its place.
        (None, "t3_thread", Expected, Err(UNAVAILABLE)),
        (None, "terminal", Expected, Ok(Terminal)),
        (Some(Chat), "terminal", Expected, Err(UNAVAILABLE)),
        // An unreadable default reads Terminal.
        (None, "garbage", Accepting, Ok(Terminal)),
        (None, "garbage", NotAccepting, Ok(Terminal)),
        // A person's choice wins over the default.
        (Some(Terminal), "t3_thread", Accepting, Ok(Terminal)),
        (Some(Terminal), "t3_thread", NotAccepting, Ok(Terminal)),
        (Some(Terminal), "t3_thread", Empty, Ok(Terminal)),
        (Some(Chat), "terminal", Accepting, Ok(Chat)),
        // Chosen Chat with no host, or one not accepting: refused, no fallback.
        (Some(Chat), "terminal", NotAccepting, Err(UNAVAILABLE)),
        (Some(Chat), "terminal", Empty, Err(UNAVAILABLE)),
    ];
    for (choice, default_host, kind, expected) in table {
        let resolved = resolve_ticket_host(choice, &setting(default_host), &slot(kind), None)
            .map_err(|error| error.code_str());
        assert_eq!(
            resolved, expected,
            "choice {choice:?}, default {default_host}, slot {kind:?}"
        );
    }
}

#[test]
fn the_refusal_is_the_chat_host_code() {
    let error = resolve_ticket_host(
        Some(RunHostKind::T3Thread),
        &setting("terminal"),
        &slot(Slot::Empty),
        None,
    )
    .unwrap_err();
    assert_eq!(error.code, TerminalLaunchErrorCode::ChatHostUnavailable);
}
