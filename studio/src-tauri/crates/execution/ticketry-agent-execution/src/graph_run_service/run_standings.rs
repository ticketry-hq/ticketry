//! The standing of every chat run a Graph Run's claims point at, read
//! through the chat host before a claim's preparation transaction opens.
//!
//! A chat run has no terminal session row, so the claim checks cannot see
//! from rows alone whether its T3 work stopped. Its host can: Ended only
//! once the end is recorded and its cleanup confirmed (D-14). With no host
//! installed, the rule replacement shares applies (`chat_run_standing`): an
//! ended run is Ended and a live one Unknown. Reading here,
//! outside the transaction, keeps host calls out of the database write lock;
//! a claim whose run is missing from the map changed after the read and is
//! refused as a claim conflict.

use std::collections::HashMap;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, launch_claim};
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_runs::RunHostKind;

use crate::execution::chat_run_standing::chat_run_standing;

/// Chat runs under one root's claims, by Agent Run id, and whether a chat
/// host was installed when they were read.
#[derive(Clone, Debug, Default)]
pub(super) struct ChatRunStandings {
    standings: HashMap<String, RunStanding>,
    host_installed: bool,
}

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
        let host_installed = chat.host().is_some();
        let mut standings = HashMap::with_capacity(chat_runs.len());
        for run in chat_runs {
            let standing = chat_run_standing(chat, &run).await;
            standings.insert(run.id, standing);
        }
        Ok(Self {
            standings,
            host_installed,
        })
    }

    /// The run's standing, if it is a chat run read here.
    pub(super) fn of(&self, agent_run_id: &str) -> Option<RunStanding> {
        self.standings.get(agent_run_id).copied()
    }

    /// True when `agent_run_id` is a live chat run and no chat host is
    /// installed to stop it: only a person's End can release it.
    pub(super) fn needs_chat_host(&self, agent_run_id: &str) -> bool {
        !self.host_installed && self.of(agent_run_id) == Some(RunStanding::Unknown)
    }

    /// True when `agent_run_id` is a chat run whose end is not confirmed.
    pub(super) fn unconfirmed(&self, agent_run_id: &str) -> bool {
        self.of(agent_run_id)
            .is_some_and(|standing| !standing.is_ended())
    }
}

#[cfg(test)]
impl ChatRunStandings {
    pub(super) fn from_pairs(pairs: &[(&str, RunStanding)], host_installed: bool) -> Self {
        Self {
            standings: pairs
                .iter()
                .map(|(run, standing)| ((*run).to_owned(), *standing))
                .collect(),
            host_installed,
        }
    }
}
