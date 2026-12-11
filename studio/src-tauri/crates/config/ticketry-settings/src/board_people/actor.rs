//! A current Board Mac and its Person. The identity selects preferences and
//! labels provenance. It carries no authority over board operations.

use sea_orm::{ConnectionTrait, DbErr, EntityTrait};
use ticketry_entities::{BoardMacEntity, PersonEntity};

use super::identity::local_board_mac_id;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoardActor {
    pub mac_id: String,
    pub mac_name: String,
    pub person_id: String,
    pub person_name: String,
}

pub async fn local_board_actor(
    database: &impl ConnectionTrait,
) -> Result<Option<BoardActor>, DbErr> {
    let Some(mac_id) = local_board_mac_id(database).await? else {
        return Ok(None);
    };
    board_actor_for_mac(database, &mac_id).await
}

pub async fn board_actor_for_mac(
    database: &impl ConnectionTrait,
    mac_id: &str,
) -> Result<Option<BoardActor>, DbErr> {
    let actor = BoardMacEntity::find_by_id(mac_id)
        .find_also_related(PersonEntity::default())
        .one(database)
        .await?;
    Ok(actor.and_then(|(mac, person)| {
        person.map(|person| BoardActor {
            mac_id: mac.id,
            mac_name: mac.name,
            person_id: person.id,
            person_name: person.name,
        })
    }))
}
