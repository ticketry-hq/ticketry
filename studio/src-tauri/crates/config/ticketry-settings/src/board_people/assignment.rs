//! Attach one local Board Mac to the Person explicitly chosen at sharing or
//! join. The chosen name establishes provenance and preference scope.

use sea_orm::{
    sea_query::OnConflict, ActiveModelTrait, ActiveValue::Set, DatabaseConnection,
    DatabaseTransaction, DbErr, EntityTrait, SqliteTransactionMode, TransactionOptions,
    TransactionTrait,
};
use ticketry_entities::{
    BoardMacActiveModel, BoardMacColumn, BoardMacEntity, PersonActiveModel, PersonEntity,
};
use uuid::Uuid;

use super::actor::{local_board_actor, BoardActor};
use super::identity::local_board_mac_id;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BoardPersonChoice {
    Existing(String),
    New { id: Uuid, name: String },
}

impl BoardPersonChoice {
    /// Keep this value across retries of the same association request.
    pub fn new_person(name: impl Into<String>) -> Self {
        Self::New {
            id: Uuid::new_v4(),
            name: name.into(),
        }
    }
}

pub async fn assign_board_person(
    database: &DatabaseConnection,
    mac_name: &str,
    choice: BoardPersonChoice,
) -> Result<BoardActor, DbErr> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let actor = assign_board_person_in(&transaction, mac_name, choice).await?;
    transaction.commit().await?;
    Ok(actor)
}

/// Associate the local Mac inside the caller's board activation transaction.
pub async fn assign_board_person_in(
    transaction: &DatabaseTransaction,
    mac_name: &str,
    choice: BoardPersonChoice,
) -> Result<BoardActor, DbErr> {
    let mac_name = checked_name(mac_name)?;
    let mac_id = local_board_mac_id(transaction)
        .await?
        .ok_or_else(|| DbErr::Custom("This installation has no Board Mac identity.".into()))?;
    let previous_actor = local_board_actor(transaction).await?;
    let (person, created) = match choice {
        BoardPersonChoice::Existing(id) => {
            let id = person_identity(&id)?;
            let person = PersonEntity::find_by_id(id)
                .one(transaction)
                .await?
                .ok_or_else(|| DbErr::RecordNotFound("Person".into()))?;
            (person, false)
        }
        BoardPersonChoice::New { id, name } => {
            let id = id.simple().to_string();
            if let Some(person) = PersonEntity::find_by_id(&id).one(transaction).await? {
                (person, false)
            } else {
                let person = PersonActiveModel {
                    id: Set(id),
                    name: Set(checked_name(&name)?),
                }
                .insert(transaction)
                .await?;
                (person, true)
            }
        }
    };

    BoardMacEntity::insert(BoardMacActiveModel {
        id: Set(mac_id.clone()),
        name: Set(mac_name.clone()),
        person_id: Set(person.id.clone()),
    })
    .on_conflict(
        OnConflict::column(BoardMacColumn::Id)
            .update_columns([BoardMacColumn::Name, BoardMacColumn::PersonId])
            .to_owned(),
    )
    .exec(transaction)
    .await?;
    if created && previous_actor.is_none() {
        super::legacy_preferences::seed(transaction, &person.id).await?;
    }
    Ok(BoardActor {
        mac_id,
        mac_name,
        person_id: person.id,
        person_name: person.name,
    })
}

/// A Person or Board Mac name, trimmed: 1 to 120 characters, no controls.
pub fn checked_name(value: &str) -> Result<String, DbErr> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 120 || value.chars().any(char::is_control) {
        return Err(DbErr::Custom(
            "Enter a name between 1 and 120 characters.".into(),
        ));
    }
    Ok(value.to_owned())
}

pub(super) fn person_identity(value: &str) -> Result<String, DbErr> {
    Uuid::parse_str(value)
        .map(|id| id.simple().to_string())
        .map_err(|_| DbErr::Custom("A valid Person identity is required.".into()))
}
