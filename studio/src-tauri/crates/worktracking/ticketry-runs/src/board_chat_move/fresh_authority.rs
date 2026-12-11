use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, DbErr, EntityTrait, QueryFilter, Statement,
};
use ticketry_entities::{BoardChatMoveReceiptColumn, BoardChatMoveReceiptEntity};
use uuid::Uuid;

use crate::{work_item_id_forms, BoardLaunchStartRefusal};

use super::{as_movement, BoardChatMove};

/// Called by the same start fence as ordinary remote Board launches.
pub(crate) async fn start_refusal(
    database: &impl ConnectionTrait,
    request_id: &str,
) -> Result<Option<BoardLaunchStartRefusal>, DbErr> {
    if Uuid::parse_str(request_id).is_err()
        || database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT 1 FROM pragma_table_info('board_chat_move_receipts')
                 WHERE name = 'launch_request_id'",
            ))
            .await?
            .is_none()
    {
        return Ok(None);
    }
    let Some(receipt) = BoardChatMoveReceiptEntity::find()
        .filter(BoardChatMoveReceiptColumn::LaunchRequestId.eq(request_id))
        .one(database)
        .await?
    else {
        return Ok(None);
    };
    let refusal = authority_refusal(database, &receipt).await?;
    if matches!(refusal, Some(BoardLaunchStartRefusal::Permanent(_))) {
        return Ok(refusal);
    }
    let movement = as_movement(
        Uuid::parse_str(&receipt.operation_id)
            .map_err(|_| DbErr::Custom("invalid Move receipt operation ID".into()))?,
        receipt,
    );
    Ok(match source_live(database, &movement).await? {
        Some(true) => refusal,
        Some(false) => Some(BoardLaunchStartRefusal::Permanent(
            "board_move_source_ended",
        )),
        None => refusal.or(Some(BoardLaunchStartRefusal::Retryable(
            "board_move_source_unverified",
        ))),
    })
}

pub(super) async fn authority_refusal(
    database: &impl ConnectionTrait,
    receipt: &<BoardChatMoveReceiptEntity as EntityTrait>::Model,
) -> Result<Option<BoardLaunchStartRefusal>, DbErr> {
    use BoardLaunchStartRefusal::{Permanent, Retryable};
    let (Some(person), Some(requires_consent)) = (
        receipt.requester_person_id.as_deref(),
        receipt.requires_remote_launch_consent,
    ) else {
        return Ok(Some(Permanent("board_move_launch_authority_missing")));
    };
    let Some(local) = ticketry_settings::local_board_actor(database).await? else {
        return Ok(Some(Permanent("remote_launch_destination_unavailable")));
    };
    if local.mac_id != receipt.destination_mac_id
        || ticketry_settings::has_departed(database, &local.mac_id).await?
        || ticketry_settings::has_departed(database, &receipt.source_mac_id).await?
    {
        return Ok(Some(Permanent("remote_launch_peer_unavailable")));
    }
    let Some(source) =
        ticketry_settings::board_actor_for_mac(database, &receipt.source_mac_id).await?
    else {
        return Ok(Some(Permanent("remote_launch_peer_unavailable")));
    };
    let actor = if requires_consent { source } else { local };
    if !matches!(
        (Uuid::parse_str(&actor.person_id), Uuid::parse_str(person)),
        (Ok(actual), Ok(expected)) if actual == expected
    ) {
        return Ok(Some(Permanent("remote_launch_person_mismatch")));
    }
    if !requires_consent {
        return Ok(None);
    }
    Ok(ticketry_settings::require_remote_launch_consent(database)
        .await
        .err()
        .map(|error| Retryable(error.code())))
}

/// Scalar lifecycle fact for the exact authenticated Board run. A missing
/// projection may still arrive, but an observed end or close is definitive.
pub(super) async fn source_live(
    database: &impl ConnectionTrait,
    movement: &BoardChatMove,
) -> Result<Option<bool>, DbErr> {
    let [public_item, compact_item] = work_item_id_forms(&movement.issue_id);
    let [public_run, compact_run] = work_item_id_forms(&movement.source.run_id);
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT (ended_at IS NULL AND closed_at IS NULL) AS live FROM board_run_presence
             WHERE board_mac_id = ? AND run_id IN (?, ?) AND issue_id IN (?, ?)
               AND host = 't3_thread' AND t3_environment_id = ? AND t3_thread_id = ?
               AND workflow_chat = ?
             ORDER BY live ASC LIMIT 1",
            [
                movement.source.mac_id.as_str().into(),
                public_run.into(),
                compact_run.into(),
                public_item.into(),
                compact_item.into(),
                movement.source.environment_id.as_str().into(),
                movement.source.thread_id.as_str().into(),
                movement.workflow_chat.into(),
            ],
        ))
        .await?
        .map(|row| row.try_get("", "live"))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{Database, Schema, TransactionTrait};

    #[tokio::test]
    async fn recovery_checks_both_memberships_requester_and_direction() {
        use BoardLaunchStartRefusal::{Permanent, Retryable};
        let database = Database::connect("sqlite::memory:").await.unwrap();
        super::super::install(&database).await.unwrap();
        ticketry_settings::install_board_people_schema(&database)
            .await
            .unwrap();
        ticketry_settings::install_board_membership_schema(&database)
            .await
            .unwrap();
        crate::install_board_run_presence(&database).await.unwrap();
        let settings = Schema::new(DbBackend::Sqlite)
            .create_table_from_entity(ticketry_entities::app_settings::Entity);
        database
            .execute_raw(DbBackend::Sqlite.build(&settings))
            .await
            .unwrap();
        let tx = database.begin().await.unwrap();
        ticketry_settings::initialize_board_mac_identity(&tx, "destination")
            .await
            .unwrap();
        tx.execute_unprepared(
            "INSERT INTO board_people VALUES
                 ('00000000-0000-0000-0000-000000000001', 'Source Person'),
                 ('00000000-0000-0000-0000-000000000002', 'Destination Person');
             INSERT INTO board_macs VALUES
                 ('source', 'Source', '00000000-0000-0000-0000-000000000001'),
                 ('destination', 'Destination', '00000000-0000-0000-0000-000000000002');
             INSERT INTO board_chat_move_receipts (
                 operation_id, issue_id, source_mac_id, source_run_id, source_environment_id,
                 source_thread_id, destination_mac_id, destination_run_id,
                 destination_environment_id, destination_thread_id, workflow_chat, phase,
                 launch_request_id, requester_person_id, requires_remote_launch_consent
             ) VALUES ('00000000-0000-0000-0000-000000000005', 'ticket', 'source', 'source-send', 'source-env',
                       'original-send-thread', 'destination', 'destination-send', 'local-env', '',
                       1, 'prepared', '00000000-0000-0000-0000-000000000003',
                       '00000000000000000000000000000001', 1),
                      ('00000000-0000-0000-0000-000000000006', 'ticket', 'source', 'source-here', 'source-env',
                       'original-here-thread', 'destination', 'destination-here', 'local-env', '',
                       0, 'prepared', '00000000-0000-0000-0000-000000000004',
                       '00000000000000000000000000000002', 0);",
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let send = "00000000-0000-0000-0000-000000000003";
        let here = "00000000-0000-0000-0000-000000000004";
        assert_eq!(
            crate::board_launch_start_refusal(&database, send)
                .await
                .unwrap(),
            Some(Retryable("remote_launch_not_accepted"))
        );
        assert_eq!(
            crate::board_launch_start_refusal(&database, here)
                .await
                .unwrap(),
            Some(Retryable("board_move_source_unverified"))
        );
        database
            .execute_unprepared(
                "INSERT INTO board_run_presence (
                    board_mac_id, run_id, issue_id, host, workflow_chat, started_at,
                    updated_at, state, t3_environment_id, t3_thread_id
                 ) VALUES ('source', 'source-send', 'ticket', 't3_thread', 1, '', '',
                           'running', 'source-env', 'original-send-thread'),
                          ('source', 'source-here', 'ticket', 't3_thread', 0, '', '',
                           'running', 'source-env', 'original-here-thread');",
            )
            .await
            .unwrap();
        assert_eq!(
            crate::board_launch_start_refusal(&database, here)
                .await
                .unwrap(),
            None
        );
        let tx = database.begin().await.unwrap();
        ticketry_settings::set_remote_launch_preference_in(&tx, true)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            crate::board_launch_start_refusal(&database, send)
                .await
                .unwrap(),
            None
        );

        database
            .execute_unprepared(
                "UPDATE board_run_presence SET ended_at = 'ended' WHERE run_id = 'source-send'",
            )
            .await
            .unwrap();
        assert_eq!(
            crate::board_launch_start_refusal(&database, send)
                .await
                .unwrap(),
            Some(Permanent("board_move_source_ended"))
        );
        database
            .execute_unprepared(
                "UPDATE board_chat_move_receipts
                 SET requester_person_id = '00000000-0000-0000-0000-000000000001'
                 WHERE operation_id = '00000000-0000-0000-0000-000000000006'",
            )
            .await
            .unwrap();
        assert_eq!(
            crate::board_launch_start_refusal(&database, here)
                .await
                .unwrap(),
            Some(Permanent("remote_launch_person_mismatch"))
        );
        database
            .execute_unprepared(
                "INSERT INTO board_mac_departures VALUES
                 ('left', 'source', 'source', 'leave')",
            )
            .await
            .unwrap();
        for request in [send, here] {
            assert_eq!(
                crate::board_launch_start_refusal(&database, request)
                    .await
                    .unwrap(),
                Some(Permanent("remote_launch_peer_unavailable"))
            );
        }
    }
}
