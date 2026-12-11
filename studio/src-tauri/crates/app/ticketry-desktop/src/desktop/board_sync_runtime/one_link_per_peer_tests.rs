use std::collections::HashMap;

use tokio::task::JoinSet;

use super::{ended, keep, ActiveLink};

const SMALLER: &str = "1b1d8c6e-0000-4000-8000-000000000001";
const LARGER: &str = "f3a90c2d-0000-4000-8000-000000000002";

/// One Mac's view: its active links and which physical connection each runs.
struct Mac {
    id: &'static str,
    active: HashMap<String, ActiveLink>,
    syncing: JoinSet<()>,
    running: HashMap<tokio::task::Id, &'static str>,
}

impl Mac {
    fn new(id: &'static str) -> Self {
        Self {
            id,
            active: HashMap::new(),
            syncing: JoinSet::new(),
            running: HashMap::new(),
        }
    }

    /// Offer the connection named `wire`, dialled by `dialer`, to this Mac.
    fn authenticated(&mut self, peer: &str, wire: &'static str, dialer: &str) -> bool {
        let started = keep(
            &mut self.active,
            &mut self.syncing,
            self.id,
            peer,
            dialer == self.id,
            std::future::pending(),
        );
        if started {
            let task = self.active[peer].task.id();
            self.running.insert(task, wire);
        }
        started
    }

    fn kept(&self, peer: &str) -> &'static str {
        self.running[&self.active[peer].task.id()]
    }
}

#[tokio::test]
async fn simultaneous_dials_leave_both_macs_on_the_same_single_link() {
    for (first, second) in [(SMALLER, LARGER), (LARGER, SMALLER)] {
        // Each Mac dials the other; both connections authenticate on both.
        let wires = [("dialled by first", first), ("dialled by second", second)];
        for first_order in [[0, 1], [1, 0]] {
            for second_order in [[0, 1], [1, 0]] {
                let mut one = Mac::new(first);
                let mut two = Mac::new(second);
                for index in first_order {
                    let (wire, dialer) = wires[index];
                    one.authenticated(second, wire, dialer);
                }
                for index in second_order {
                    let (wire, dialer) = wires[index];
                    two.authenticated(first, wire, dialer);
                }
                let expected = if first == SMALLER {
                    "dialled by first"
                } else {
                    "dialled by second"
                };
                assert_eq!(one.kept(second), expected);
                assert_eq!(two.kept(first), expected);
                assert_eq!(one.active.len(), 1);
                assert_eq!(two.active.len(), 1);
            }
        }
    }
}

#[tokio::test]
async fn a_replaced_link_ending_does_not_evict_its_replacement() {
    let mut mac = Mac::new(SMALLER);
    // The larger Mac's dial arrives first, then this Mac's own preferred dial.
    assert!(mac.authenticated(LARGER, "incoming", LARGER));
    assert!(mac.authenticated(LARGER, "outgoing", SMALLER));
    assert_eq!(mac.kept(LARGER), "outgoing");
    // A later non-preferred connection is discarded without touching it.
    assert!(!mac.authenticated(LARGER, "late incoming", LARGER));

    let replaced = mac.syncing.join_next_with_id().await.unwrap().unwrap_err();
    assert!(replaced.is_cancelled());
    assert_eq!(mac.running[&replaced.id()], "incoming");
    assert_eq!(ended(&mac.active, replaced.id()), None);
    assert_eq!(mac.kept(LARGER), "outgoing");

    mac.active[LARGER].abort();
    let current = mac.syncing.join_next_with_id().await.unwrap().unwrap_err();
    assert_eq!(ended(&mac.active, current.id()).as_deref(), Some(LARGER));
}
