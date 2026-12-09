use sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect, SelectTwo,
    TransactionTrait,
};

use ticketry_entities::{agent_run, launch_material};

use super::{title, InstantRunTicket};

pub const INSTANT_RUN_TICKET_LIMIT: u64 = 100;

/// Ended chat runs listed after the live ones. Their own bound, so ended chats
/// never push a live Conversation out of the list. Closed and not-closed
/// ended chats each get this bound, so closing chats never pushes an ended
/// one out either.
pub(crate) const ENDED_CHAT_TICKET_LIMIT: u64 = 20;

const CHAT_HOST: &str = "t3_thread";

#[derive(Clone)]
pub struct InstantRunTicketQuery {
    database: DatabaseConnection,
}

impl InstantRunTicketQuery {
    pub fn new(database: DatabaseConnection) -> Self {
        Self { database }
    }

    /// Live Instant runs (newest first), then the most recently ended chat
    /// runs that are not closed, then the most recently ended closed ones,
    /// flagged by `closed_at`. Closed rows are returned only so "N ended
    /// today" keeps counting them; the page hides them. Ended terminal
    /// Conversations are not listed. The three parts are read in one
    /// transaction, so an end, close or reopen committing meanwhile cannot
    /// list a run twice or drop it.
    pub async fn list(
        &self,
        project_id: &str,
        module_id: &str,
    ) -> Result<Vec<InstantRunTicket>, sea_orm::DbErr> {
        let snapshot = self.database.begin().await?;
        let live = instant_rows(project_id, module_id)
            .filter(agent_run::Column::EndedAt.is_null())
            .order_by_desc(launch_material::Column::CreatedAt)
            .order_by_desc(launch_material::Column::AgentRunId)
            .limit(INSTANT_RUN_TICKET_LIMIT)
            .all(&snapshot)
            .await?;
        let ended = ended_chat_rows(project_id, module_id)
            .filter(agent_run::Column::ClosedAt.is_null())
            .all(&snapshot)
            .await?;
        let closed = ended_chat_rows(project_id, module_id)
            .filter(agent_run::Column::ClosedAt.is_not_null())
            .all(&snapshot)
            .await?;
        snapshot.commit().await?;

        Ok(live
            .into_iter()
            .chain(ended)
            .chain(closed)
            .filter_map(|(material, run)| run.map(|run| ticket(material, run)))
            .collect())
    }
}

fn instant_rows(
    project_id: &str,
    module_id: &str,
) -> SelectTwo<launch_material::Entity, agent_run::Entity> {
    launch_material::Entity::find()
        .find_also_related(agent_run::Entity)
        .filter(launch_material::Column::ProjectId.eq(project_id))
        .filter(launch_material::Column::ModuleId.eq(module_id))
        .filter(launch_material::Column::Scope.eq("instant"))
        .filter(agent_run::Column::Id.is_not_null())
}

fn ended_chat_rows(
    project_id: &str,
    module_id: &str,
) -> SelectTwo<launch_material::Entity, agent_run::Entity> {
    instant_rows(project_id, module_id)
        .filter(agent_run::Column::Host.eq(CHAT_HOST))
        .filter(agent_run::Column::EndedAt.is_not_null())
        .order_by_desc(agent_run::Column::EndedAt)
        .order_by_desc(launch_material::Column::AgentRunId)
        .limit(ENDED_CHAT_TICKET_LIMIT)
}

fn ticket(material: launch_material::Model, run: agent_run::Model) -> InstantRunTicket {
    let end_kind = run.ended_at.as_ref().map(|_| run.status.clone());
    InstantRunTicket {
        agent_run_id: run.id,
        title: run
            .conversation_title
            .clone()
            .unwrap_or_else(|| title::from_prompt(material.prompt.as_deref())),
        user_title: run.conversation_title,
        started_at: run.started_at,
        host: run.host,
        t3_thread_id: run.t3_thread_id,
        ended_at: run.ended_at,
        end_kind,
        outside_activity_at: run.t3_outside_activity_at,
        closed_at: run.closed_at,
    }
}
