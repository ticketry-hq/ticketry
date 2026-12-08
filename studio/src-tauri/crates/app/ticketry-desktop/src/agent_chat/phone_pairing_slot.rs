//! The one outstanding phone pairing link for this app, and a generation.
//!
//! A new code, a route change and a page reload each take the outstanding id
//! (for the caller to withdraw) and move the generation, so a link minted
//! while that happened finishes stale and its caller withdraws it too. The
//! slot runs no CLI and holds no credential or QR image. A code outstanding at
//! quit is not withdrawn: it lapses within 5 minutes.

use std::sync::Mutex;

use chrono::{DateTime, Utc};

/// A minted link the page may still be showing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OutstandingLink {
    pub(crate) id: String,
    /// When the server minted it, so a phone session issued at or after it
    /// counts as paired by this link.
    pub(crate) minted_at: DateTime<Utc>,
    pub(crate) expires_at: DateTime<Utc>,
}

/// What `finish_create` did with a new link.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SlotFinish {
    Stored,
    /// The generation moved while the link was minted; withdraw it.
    Stale(OutstandingLink),
}

#[derive(Default)]
struct SlotState {
    generation: u64,
    outstanding: Option<OutstandingLink>,
}

/// Managed state in the agent-chat build.
#[derive(Default)]
pub(crate) struct PhonePairingSlot(Mutex<SlotState>);

impl PhonePairingSlot {
    fn state(&self) -> std::sync::MutexGuard<'_, SlotState> {
        self.0.lock().expect("phone pairing slot lock poisoned")
    }

    /// Starts a create: takes the outstanding id to withdraw and moves the
    /// generation, so an earlier create still in flight finishes stale.
    pub(crate) fn begin_create(&self) -> (Option<String>, u64) {
        let mut state = self.state();
        state.generation += 1;
        let previous = state.outstanding.take().map(|link| link.id);
        (previous, state.generation)
    }

    /// Stores `link` unless the generation moved since `generation`.
    pub(crate) fn finish_create(&self, link: OutstandingLink, generation: u64) -> SlotFinish {
        let mut state = self.state();
        if state.generation != generation {
            return SlotFinish::Stale(link);
        }
        state.outstanding = Some(link);
        SlotFinish::Stored
    }

    /// The outstanding link when its id is `id`.
    pub(crate) fn outstanding(&self, id: &str) -> Option<OutstandingLink> {
        self.state()
            .outstanding
            .clone()
            .filter(|link| link.id == id)
    }

    /// Takes the outstanding link when its id is `id`; a stale id is a no-op.
    pub(crate) fn take_if(&self, id: &str) -> Option<OutstandingLink> {
        let mut state = self.state();
        if state.outstanding.as_ref().is_some_and(|link| link.id == id) {
            state.outstanding.take()
        } else {
            None
        }
    }

    /// A page reload or route change: moves the generation and takes the
    /// outstanding id for the caller to withdraw.
    pub(crate) fn reset_for_reload(&self) -> Option<String> {
        let mut state = self.state();
        state.generation += 1;
        state.outstanding.take().map(|link| link.id)
    }

    #[cfg(test)]
    pub(crate) fn generation(&self) -> u64 {
        self.state().generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str) -> OutstandingLink {
        let now = Utc::now();
        OutstandingLink {
            id: id.to_owned(),
            minted_at: now,
            expires_at: now + chrono::Duration::minutes(5),
        }
    }

    #[test]
    fn phone_pairing_slot_begin_create_returns_the_previous_id() {
        let slot = PhonePairingSlot::default();
        let (previous, generation) = slot.begin_create();
        assert_eq!(previous, None);
        assert_eq!(
            slot.finish_create(link("a"), generation),
            SlotFinish::Stored
        );
        let (previous, generation) = slot.begin_create();
        assert_eq!(previous.as_deref(), Some("a"));
        assert_eq!(
            slot.finish_create(link("b"), generation),
            SlotFinish::Stored
        );
        assert_eq!(slot.outstanding("b").map(|l| l.id), Some("b".to_owned()));
        assert_eq!(slot.outstanding("a"), None);
    }

    #[test]
    fn phone_pairing_slot_take_if_ignores_a_stale_id() {
        let slot = PhonePairingSlot::default();
        let (_, generation) = slot.begin_create();
        slot.finish_create(link("b"), generation);
        assert_eq!(slot.take_if("a"), None);
        assert_eq!(slot.take_if("b").map(|l| l.id), Some("b".to_owned()));
        assert_eq!(slot.take_if("b"), None);
    }

    #[test]
    fn phone_pairing_slot_a_reload_during_create_makes_it_stale() {
        let slot = PhonePairingSlot::default();
        let (_, generation) = slot.begin_create();
        assert_eq!(slot.reset_for_reload(), None);
        let finish = slot.finish_create(link("new"), generation);
        assert!(
            matches!(finish, SlotFinish::Stale(ref l) if l.id == "new"),
            "{finish:?}"
        );
        assert_eq!(slot.outstanding("new"), None);
    }

    #[test]
    fn phone_pairing_slot_a_second_create_makes_the_first_stale() {
        let slot = PhonePairingSlot::default();
        let (_, first) = slot.begin_create();
        let (_, second) = slot.begin_create();
        assert!(matches!(
            slot.finish_create(link("one"), first),
            SlotFinish::Stale(_)
        ));
        assert_eq!(slot.finish_create(link("two"), second), SlotFinish::Stored);
    }

    #[test]
    fn phone_pairing_slot_reload_takes_the_outstanding_id() {
        let slot = PhonePairingSlot::default();
        let (_, generation) = slot.begin_create();
        slot.finish_create(link("a"), generation);
        let before = slot.generation();
        assert_eq!(slot.reset_for_reload().as_deref(), Some("a"));
        assert_eq!(slot.generation(), before + 1);
        assert_eq!(slot.reset_for_reload(), None);
    }
}
