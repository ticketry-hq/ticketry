//! Project the board journal's public status into the facts Settings and the
//! footer name: this Mac's unfinished or expired join, and the Macs whose
//! history this Mac still keeps.

use sea_orm::DatabaseConnection;
use serde::Serialize;
use ticketry_board_sync::{BoardJournalStatus, JournalWaitReason};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BoardJournalNotices {
    #[serde(skip_serializing_if = "Option::is_none")]
    join: Option<JoinNotice>,
    /// Board Macs this Mac keeps history for, and why.
    history_kept_for: Vec<HistoryKept>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryKept {
    mac_id: String,
    reason: HistoryReason,
}

/// Ordered so a Mac listed for several reasons keeps the most specific one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
enum HistoryReason {
    /// A Board Mac that has not received every held change yet.
    CatchingUp,
    /// A Mac joining through this one.
    Joining,
    /// A removed Mac whose last position still holds history for the others.
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct JoinNotice {
    source_mac_id: String,
    state: JoinState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum JoinState {
    /// The joined copy syncs only with its source until the source confirms it.
    Finishing,
    /// The source refused the join after its offer lapsed.
    Expired,
}

/// Read the journal status. A Mac that never shared has no journal to report.
pub(super) async fn read(database: &DatabaseConnection) -> BoardJournalNotices {
    ticketry_board_sync::board_journal_status(database)
        .await
        .map(project)
        .unwrap_or_default()
}

fn project(status: BoardJournalStatus) -> BoardJournalNotices {
    let join = status
        .join
        .filter(|join| !join.completed)
        .map(|join| JoinNotice {
            source_mac_id: join.source_mac,
            state: if join.lapsed {
                JoinState::Expired
            } else {
                JoinState::Finishing
            },
        });
    let mut kept = std::collections::BTreeMap::<String, HistoryReason>::new();
    for wait in status.waiting_on {
        let (mac_id, reason) = match wait.reason {
            JournalWaitReason::PendingJoin { joiner } => (joiner, HistoryReason::Joining),
            JournalWaitReason::Departing => (wait.mac_id, HistoryReason::Removed),
            JournalWaitReason::NotAcknowledged | JournalWaitReason::Draining => {
                (wait.mac_id, HistoryReason::CatchingUp)
            }
        };
        let entry = kept.entry(mac_id).or_insert(reason);
        *entry = (*entry).max(reason);
    }
    let history_kept_for = kept
        .into_iter()
        .map(|(mac_id, reason)| HistoryKept { mac_id, reason })
        .collect();
    BoardJournalNotices {
        join,
        history_kept_for,
    }
}

impl BoardJournalNotices {
    /// The source an unfinished join must sync through first, if any.
    pub(super) fn finishing_through(&self) -> Option<&str> {
        self.join
            .as_ref()
            .filter(|join| join.state == JoinState::Finishing)
            .map(|join| join.source_mac_id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use ticketry_board_sync::{JoinProgress, JournalWait};

    use super::*;

    fn status(join: Option<JoinProgress>, waiting_on: Vec<JournalWait>) -> BoardJournalStatus {
        BoardJournalStatus {
            held_changes: 3,
            held_tombstones: 1,
            waiting_on,
            join,
        }
    }

    fn join(completed: bool, lapsed: bool) -> Option<JoinProgress> {
        Some(JoinProgress {
            source_mac: "mac-source".into(),
            completed,
            lapsed,
        })
    }

    #[test]
    fn an_unfinished_join_names_its_source_and_an_expired_one_says_so() {
        let finishing = project(status(join(false, false), vec![]));
        assert_eq!(finishing.finishing_through(), Some("mac-source"));
        assert_eq!(
            serde_json::to_value(&finishing).unwrap(),
            serde_json::json!({
                "join": { "sourceMacId": "mac-source", "state": "finishing" },
                "historyKeptFor": [],
            })
        );
        let expired = project(status(join(false, true), vec![]));
        assert_eq!(expired.finishing_through(), None);
        assert_eq!(
            serde_json::to_value(&expired).unwrap()["join"]["state"],
            "expired"
        );
        assert_eq!(project(status(join(true, false), vec![])).join, None);
        assert_eq!(project(status(None, vec![])), BoardJournalNotices::default());
    }

    #[test]
    fn history_is_kept_for_each_waiting_mac_with_its_reason_and_a_joiner_by_its_own_id() {
        let wait = |mac: &str, reason| JournalWait {
            mac_id: mac.into(),
            reason,
        };
        let notices = project(status(
            None,
            vec![
                wait("mac-b", JournalWaitReason::NotAcknowledged),
                wait("mac-a", JournalWaitReason::Draining),
                wait("mac-local", JournalWaitReason::PendingJoin {
                    joiner: "mac-new".into(),
                }),
                wait("mac-b", JournalWaitReason::Departing),
            ],
        ));
        assert_eq!(
            serde_json::to_value(&notices.history_kept_for).unwrap(),
            serde_json::json!([
                { "macId": "mac-a", "reason": "catching-up" },
                { "macId": "mac-b", "reason": "removed" },
                { "macId": "mac-new", "reason": "joining" },
            ])
        );
    }
}
