//! First-contact checks for a Mac that installed a join snapshot.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

use crate::{
    join_enrollment::{self, JoinProvenance},
    join_pin::{self, OfferState},
};

async fn is_member(db: &impl ConnectionTrait, mac: &str) -> Result<bool, DbErr> {
    Ok(db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_macs WHERE id = ?",
            [mac.into()],
        ))
        .await?
        .is_some())
}

/// For the authenticated peer, return the source's view of its offer.
/// The peer compares a live generation with the one it installed.
pub(crate) async fn offer_for_peer(
    db: &impl ConnectionTrait,
    peer: &str,
) -> Result<(bool, Option<String>), DbErr> {
    let (enrolled, offer) = join_pin::offer_state(db, peer).await?;
    if enrolled {
        return Ok((false, None));
    }
    match offer {
        OfferState::Live(generation) => Ok((false, Some(generation))),
        OfferState::Lapsed | OfferState::None => Ok((true, None)),
    }
}

pub(crate) async fn admit(
    db: &impl ConnectionTrait,
    local: &str,
    peer: &str,
    provenance: Option<&JoinProvenance>,
) -> Result<(), DbErr> {
    let Some(join) = provenance else {
        return Ok(());
    };
    if join.source_mac == local {
        let (lapsed, generation) = offer_for_peer(db, peer).await?;
        if lapsed || generation.is_some_and(|live| live != join.offer_generation) {
            return Err(join_enrollment::expired());
        }
    } else if !is_member(db, peer).await?
        && ticketry_settings::has_departed(db, &join.source_mac).await?
    {
        return Err(DbErr::Custom(
            "This Mac joined through a removed Mac. Join again through a current Board Mac.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, TransactionTrait};
    use ticketry_runs::RunsServices;

    use super::*;

    #[tokio::test]
    async fn batch_refuses_a_lapsed_joiner_after_hello() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let local = uuid::Uuid::new_v4().to_string();
        let peer = uuid::Uuid::new_v4().to_string();
        crate::initialize_clock(&db, &local).await.unwrap();
        crate::set_wall_clock_override(&db, Some(0)).await.unwrap();
        ticketry_settings::install_board_people_schema(&db)
            .await
            .unwrap();
        ticketry_settings::install_board_membership_schema(&db)
            .await
            .unwrap();
        let person = uuid::Uuid::new_v4().to_string();
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_people VALUES (?, 'Alex')",
            [person.as_str().into()],
        ))
        .await
        .unwrap();
        let hello = JoinProvenance {
            source_mac: local.clone(),
            offer_generation: uuid::Uuid::new_v4().to_string(),
        };
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_sync_join_pins(peer_id,snapshot_after,offer_generation) VALUES (?, 0, ?)",
            [peer.as_str().into(), hello.offer_generation.as_str().into()],
        )).await.unwrap();
        admit(&db, &local, &peer, Some(&hello)).await.unwrap();
        let concurrent = db.begin().await.unwrap();
        concurrent
            .execute_unprepared("UPDATE board_sync_join_pins SET lapsed = 1")
            .await
            .unwrap();
        concurrent.commit().await.unwrap();
        let runs = RunsServices::new(db.clone());
        let change = crate::change::Change {
            sequence: 1,
            change_id: uuid::Uuid::new_v4().simple().to_string(),
            mac_id: peer.clone(),
            physical_ms: 1,
            logical: 0,
            author: Some(crate::change::Author {
                person_id: person.clone(),
                person_name: "Alex".into(),
                mac_name: "Joining Mac".into(),
            }),
            table_name: "board_macs".into(),
            row_id: peer.clone(),
            fields: vec!["name".into(), "person_id".into()],
            present: true,
            seen: Default::default(),
            row: serde_json::json!({"id":peer,"name":"Joining Mac","person_id":person}),
        };
        let ack = crate::acknowledgement::Acknowledgement {
            received_through: 0,
            drain_through: 1,
            settled_through: 0,
        };
        let apply = || {
            crate::apply::batch(
                &db,
                runs.stream().events(),
                &peer,
                false,
                ack,
                Some(&hello),
                std::slice::from_ref(&change),
            )
        };
        let err = apply().await.unwrap_err();
        assert_eq!(err.to_string(), join_enrollment::expired().to_string());
        assert!(!is_member(&db, &peer).await.unwrap());
        assert!(crate::change_log::after(&db, 0, 1)
            .await
            .unwrap()
            .is_empty());
        db.execute_unprepared("UPDATE board_sync_join_pins SET lapsed = 0")
            .await
            .unwrap();
        apply().await.unwrap();
        assert!(is_member(&db, &peer).await.unwrap());
    }
}
