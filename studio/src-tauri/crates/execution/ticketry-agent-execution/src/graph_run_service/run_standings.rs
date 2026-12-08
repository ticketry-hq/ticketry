//! The standing of every chat run a Graph Run's claims point at, read
//! through the chat host before a claim's preparation transaction opens.
//!
//! A chat run has no terminal session row, so the claim checks cannot see
//! from rows alone whether its T3 work stopped. Its host can: Ended only
//! once the end is recorded and its cleanup confirmed (D-14). Reading here,
//! outside the transaction, keeps host calls out of the database write lock;
//! a claim whose run is missing from the map changed after the read and is
//! refused as a claim conflict.

use std::collections::HashMap;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, launch_claim};
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_runs::RunHostKind;

/// Chat runs under one root's claims, by Agent Run id.
#[derive(Clone, Debug, Default)]
pub(super) struct ChatRunStandings(HashMap<String, RunStanding>);

impl ChatRunStandings {
    pub(super) async fn read(
        database: &DatabaseConnection,
        chat: &ChatHostSlot,
        root_id: &str,
    ) -> Result<Self, sea_orm::DbErr> {
        let runs: Vec<String> = launch_claim::Entity::find()
            .filter(launch_claim::Column::RootId.eq(root_id))
            .all(database)
            .await?
            .into_iter()
            .map(|claim| claim.agent_run_id)
            .collect();
        let chat_runs = agent_run::Entity::find()
            .filter(agent_run::Column::Id.is_in(runs))
            .filter(agent_run::Column::Host.eq(RunHostKind::T3Thread.as_str()))
            .all(database)
            .await?;
        let mut standings = HashMap::with_capacity(chat_runs.len());
        for run in chat_runs {
            let standing = chat.standing(&run.id).await;
            standings.insert(run.id, standing);
        }
        Ok(Self(standings))
    }

    /// The run's standing, if it is a chat run read here.
    pub(super) fn of(&self, agent_run_id: &str) -> Option<RunStanding> {
        self.0.get(agent_run_id).copied()
    }

    /// True when `agent_run_id` is a chat run whose end is not confirmed.
    pub(super) fn unconfirmed(&self, agent_run_id: &str) -> bool {
        self.of(agent_run_id)
            .is_some_and(|standing| !standing.is_ended())
    }
}

#[cfg(test)]
impl ChatRunStandings {
    pub(super) fn from_pairs(pairs: &[(&str, RunStanding)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(run, standing)| ((*run).to_owned(), *standing))
                .collect(),
        )
    }
}
