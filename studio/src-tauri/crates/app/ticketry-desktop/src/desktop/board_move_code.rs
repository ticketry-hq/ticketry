//! Code-phase Board commands. The conversation owner must lend an approved
//! Move permit before this transport can inspect or change a checkout.

use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter,
    Statement,
};
use serde::{Deserialize, Serialize};
use ticketry_entities::{BoardWorktreePresenceColumn as Worktree, BoardWorktreePresenceEntity};
use ticketry_runs::{work_item_id_forms, RunHostKind};
use ticketry_workspace_runtime::{
    MoveCodeError, MoveCodeTransfer, MoveDestination, WorktreeOperations,
};
use uuid::Uuid;

use super::BoardCommandOutcome;

#[path = "board_move_code/peer.rs"]
mod peer;
#[path = "board_move_code/permits.rs"]
mod permits;

#[allow(unused_imports)]
pub(in crate::desktop) use peer::BoardMoveCodePeer;
use permits::TransferState;
#[allow(unused_imports)]
pub(in crate::desktop) use permits::{MoveCodePermitStore, SourceMoveAcknowledgement};

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::desktop) struct MoveCodeScope {
    pub(in crate::desktop) operation_id: String,
    pub(in crate::desktop) task_id: String,
    pub(in crate::desktop) source_run_id: String,
    pub(in crate::desktop) requester_person_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::desktop) struct ReceiveMoveCode {
    pub(in crate::desktop) scope: MoveCodeScope,
    pub(in crate::desktop) transfer: MoveCodeTransfer,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::desktop) enum ConfirmedBy {
    /// The sender's owning T3 environment confirmed a person's Send to.
    #[allow(dead_code)]
    Source,
    /// This destination's locally saved Move here approval.
    #[allow(dead_code)]
    Destination,
}

/// The owning conversation coordinator approves this exact Move scope.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::desktop) struct ConfirmedMoveCode {
    pub(in crate::desktop) scope: MoveCodeScope,
    pub(in crate::desktop) source_mac: String,
    pub(in crate::desktop) source_environment: String,
    pub(in crate::desktop) destination_mac: String,
    pub(in crate::desktop) destination_environment: String,
    pub(in crate::desktop) confirmed_by: ConfirmedBy,
}

pub(in crate::desktop) struct MoveCodeReceiver<'a> {
    pub(in crate::desktop) permits: &'a MoveCodePermitStore<'a>,
    pub(in crate::desktop) worktrees: &'a WorktreeOperations,
    pub(in crate::desktop) source_environment: &'a str,
    pub(in crate::desktop) destination_environment: &'a str,
}

pub(super) async fn observe(
    database: &DatabaseConnection,
    peer: &str,
    scope: MoveCodeScope,
    receiver: Option<MoveCodeReceiver<'_>>,
) -> BoardCommandOutcome {
    let Some(receiver) = receiver else {
        return proof_required();
    };
    let observed = async {
        let permit = receiver.authorize(database, peer, &scope).await?;
        receiver.require_live_source(database, &permit).await?;
        receiver
            .worktrees
            .observe_move_worktree_code(&scope.task_id)
            .await
    }
    .await;
    BoardCommandOutcome::MoveCodeObserved(observed)
}

pub(super) async fn receive(
    database: &DatabaseConnection,
    peer: &str,
    request: ReceiveMoveCode,
    receiver: Option<MoveCodeReceiver<'_>>,
) -> BoardCommandOutcome {
    let Some(receiver) = receiver else {
        return proof_required();
    };
    let applied = async {
        let ReceiveMoveCode { scope, transfer } = request;
        let permit = receiver.authorize(database, peer, &scope).await?;
        if !matches_transfer(&scope, &transfer) {
            return Err(MoveCodeError::InvalidRequest);
        }
        // The checkpoint can be newer than the last published HEAD. The
        // authenticated source must still own and publish this exact branch.
        let published = BoardWorktreePresenceEntity::find()
            .filter(Worktree::BoardMacId.eq(peer))
            .filter(Worktree::TaskId.is_in(ticketry_runs::work_item_id_forms(&scope.task_id)))
            .filter(Worktree::Available.eq(true))
            .filter(Worktree::Branch.eq(&transfer.branch))
            .one(database)
            .await
            .map_err(|_| MoveCodeError::CheckoutUnavailable)?;
        if published.is_none() {
            return Err(MoveCodeError::CheckoutUnavailable);
        }
        match receiver
            .permits
            .transfer_state(&permit, &transfer)
            .map_err(permit_refusal)?
        {
            TransferState::Applied => return Ok(()),
            TransferState::Bound => {}
            TransferState::Unbound => {
                receiver.require_live_source(database, &permit).await?;
                if permit.confirmed_by == ConfirmedBy::Source {
                    ticketry_settings::require_remote_launch_consent(database)
                        .await
                        .map_err(|_| MoveCodeError::DestinationUnreachable)?;
                }
                receiver
                    .permits
                    .bind_transfer(&permit, &transfer)
                    .map_err(permit_refusal)?;
            }
        }
        receiver
            .worktrees
            .receive_verified_move_worktree_code(transfer.clone())
            .await?;
        receiver
            .permits
            .mark_applied(&permit, &transfer)
            .map_err(permit_refusal)
    }
    .await;
    BoardCommandOutcome::MoveCodeReceived(applied)
}

impl MoveCodeReceiver<'_> {
    pub(in crate::desktop) async fn authorize(
        &self,
        database: &DatabaseConnection,
        peer: &str,
        scope: &MoveCodeScope,
    ) -> Result<ConfirmedMoveCode, MoveCodeError> {
        let permit = self
            .permits
            .load(&scope.operation_id)
            .map_err(permit_refusal)?
            .ok_or(MoveCodeError::InvalidRequest)?;
        if peer != permit.source_mac
            || self.source_environment != permit.source_environment
            || self.destination_environment != permit.destination_environment
            || scope != &permit.scope
        {
            return Err(MoveCodeError::InvalidRequest);
        }
        let (local, source) = active_participants(database, &permit.destination_mac, peer).await?;
        let requester = match permit.confirmed_by {
            ConfirmedBy::Source => source,
            ConfirmedBy::Destination => local,
        };
        if !same_id(&requester.person_id, &scope.requester_person_id) {
            return Err(MoveCodeError::InvalidRequest);
        }
        Ok(permit)
    }

    pub(in crate::desktop) async fn require_live_source(
        &self,
        database: &DatabaseConnection,
        permit: &ConfirmedMoveCode,
    ) -> Result<(), MoveCodeError> {
        let scope = &permit.scope;
        let item = ticketry_work_management::work_item(database, &scope.task_id)
            .await
            .map_err(|_| MoveCodeError::InvalidRequest)?
            .filter(|item| !item.is_archived)
            .ok_or(MoveCodeError::InvalidRequest)?;
        // Open ended chats remain visible in the Board holding. This guard
        // needs the source-owned lifecycle fact as well as current reachability.
        let [public_ticket, compact_ticket] = work_item_id_forms(&item.id);
        let [public_run, compact_run] = work_item_id_forms(&scope.source_run_id);
        let live = database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1
             FROM board_run_presence AS presence
             JOIN board_run_reachability AS link
               ON link.board_mac_id = presence.board_mac_id
             WHERE presence.board_mac_id = ? AND link.reachable = 1
               AND presence.issue_id IN (?, ?) AND presence.run_id IN (?, ?)
               AND presence.host = ? AND presence.t3_environment_id = ?
               AND presence.t3_thread_id <> ''
               AND presence.ended_at IS NULL AND presence.closed_at IS NULL",
                [
                    permit.source_mac.as_str().into(),
                    public_ticket.into(),
                    compact_ticket.into(),
                    public_run.into(),
                    compact_run.into(),
                    RunHostKind::T3_THREAD.into(),
                    permit.source_environment.as_str().into(),
                ],
            ))
            .await
            .map_err(|_| MoveCodeError::DestinationUnreachable)?;
        if live.is_none() {
            return Err(MoveCodeError::DestinationUnreachable);
        }
        Ok(())
    }
}

impl MoveCodeScope {
    fn valid(&self) -> bool {
        [
            &self.operation_id,
            &self.task_id,
            &self.source_run_id,
            &self.requester_person_id,
        ]
        .iter()
        .all(|identity| Uuid::parse_str(identity).is_ok())
    }
}

async fn active_participants(
    database: &DatabaseConnection,
    local: &str,
    peer: &str,
) -> Result<(ticketry_settings::BoardActor, ticketry_settings::BoardActor), MoveCodeError> {
    let unavailable = |_| MoveCodeError::DestinationUnreachable;
    let local = ticketry_settings::local_board_actor(database)
        .await
        .map_err(unavailable)?
        .filter(|actor| actor.mac_id == local && actor.mac_id != peer)
        .ok_or(MoveCodeError::DestinationUnreachable)?;
    let peer = ticketry_settings::board_actor_for_mac(database, peer)
        .await
        .map_err(unavailable)?
        .ok_or(MoveCodeError::DestinationUnreachable)?;
    if ticketry_settings::has_departed(database, &local.mac_id)
        .await
        .map_err(unavailable)?
        || ticketry_settings::has_departed(database, &peer.mac_id)
            .await
            .map_err(unavailable)?
    {
        return Err(MoveCodeError::DestinationUnreachable);
    }
    Ok((local, peer))
}

fn same_id(left: &str, right: &str) -> bool {
    Uuid::parse_str(left)
        .ok()
        .is_some_and(|left| Uuid::parse_str(right) == Ok(left))
}

fn matches_transfer(scope: &MoveCodeScope, transfer: &MoveCodeTransfer) -> bool {
    same_id(&scope.operation_id, &transfer.operation_id)
        && same_id(&scope.task_id, &transfer.task_id)
        && finite_branch(&transfer.branch)
        && [40, 64].contains(&transfer.commit.len())
        && hex(&transfer.commit)
        && transfer
            .expected
            .branch
            .as_deref()
            .is_none_or(finite_branch)
        && transfer
            .expected
            .head
            .as_ref()
            .is_none_or(|head| [40, 64].contains(&head.len()) && hex(head))
        && transfer
            .expected
            .repository
            .as_ref()
            .is_some_and(|digest| digest.len() == 64 && hex(digest))
}

fn finite_branch(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 255
        && !branch.starts_with('/')
        && !branch
            .chars()
            .any(|byte| byte.is_control() || matches!(byte, ':' | '\\'))
}

fn hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn proof_required() -> BoardCommandOutcome {
    BoardCommandOutcome::Refused("move_code_proof_required".into())
}

fn permit_refusal(_: std::io::Error) -> MoveCodeError {
    MoveCodeError::InvalidRequest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ReceiveMoveCode {
        let scope = MoveCodeScope {
            operation_id: Uuid::new_v4().simple().to_string(),
            task_id: Uuid::new_v4().simple().to_string(),
            source_run_id: Uuid::new_v4().simple().to_string(),
            requester_person_id: Uuid::new_v4().simple().to_string(),
        };
        let transfer = MoveCodeTransfer {
            operation_id: scope.operation_id.clone(),
            task_id: scope.task_id.clone(),
            branch: "ticket/feature".into(),
            commit: "c".repeat(40),
            expected: MoveDestination {
                module_folder: true,
                repository: Some("d".repeat(64)),
                ..Default::default()
            },
        };
        ReceiveMoveCode { scope, transfer }
    }

    #[tokio::test]
    async fn wire_commands_refuse_without_a_confirmed_conversation_move() {
        let database = DatabaseConnection::default();
        let request = request();
        let outcomes = [
            observe(&database, "paired-mac", request.scope.clone(), None).await,
            receive(&database, "paired-mac", request, None).await,
        ];
        for outcome in outcomes {
            assert!(matches!(
                outcome, BoardCommandOutcome::Refused(code) if code == "move_code_proof_required"
            ));
        }
    }

    #[test]
    fn transfer_must_keep_the_approved_scope_and_reveal_no_local_checkout_address() {
        let ReceiveMoveCode { scope, transfer } = request();
        assert!(scope.valid());
        assert!(matches_transfer(&scope, &transfer));
        assert!(!matches_transfer(
            &scope,
            &MoveCodeTransfer {
                task_id: Uuid::new_v4().simple().to_string(),
                ..transfer.clone()
            }
        ));
        assert!(!matches_transfer(
            &scope,
            &MoveCodeTransfer {
                branch: "/Users/person/private-checkout".into(),
                ..transfer.clone()
            }
        ));
        let mut transfer = transfer;
        transfer.expected.repository = Some("https://example.invalid/repository".into());
        assert!(!matches_transfer(&scope, &transfer));
    }
}
