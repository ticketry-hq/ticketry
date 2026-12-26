use sea_orm::{
    ColumnTrait, DatabaseConnection, DatabaseTransaction, DbErr, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, SelectTwo, TransactionTrait,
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

    /// The project's Conversations: those of `module_id`, or of every module
    /// when it is absent. Each module's rows stand together, in the order and
    /// within the limits a call naming that module gets, so a busy module
    /// never pushes another module's Conversations out. Everything is read in
    /// one transaction, so an end, close or reopen committing meanwhile cannot
    /// list a run twice or drop it.
    pub async fn list(
        &self,
        project_id: &str,
        module_id: Option<&str>,
    ) -> Result<Vec<InstantRunTicket>, DbErr> {
        let snapshot = self.database.begin().await?;
        let modules = match module_id {
            Some(module_id) => vec![module_id.to_owned()],
            None => modules_with_conversations(&snapshot, project_id).await?,
        };
        let mut tickets = Vec::new();
        for module_id in modules {
            tickets.extend(module_tickets(&snapshot, project_id, &module_id).await?);
        }
        snapshot.commit().await?;
        Ok(tickets)
    }
}

/// Live Instant runs (newest first), then the most recently ended chat runs
/// that are not closed, then the most recently ended closed ones, flagged by
/// `closed_at`. Closed rows are returned only so "N ended today" keeps
/// counting them; the page hides them. Ended terminal Conversations are not
/// listed.
async fn module_tickets(
    snapshot: &DatabaseTransaction,
    project_id: &str,
    module_id: &str,
) -> Result<Vec<InstantRunTicket>, DbErr> {
    let live = instant_rows(project_id, module_id)
        .filter(agent_run::Column::EndedAt.is_null())
        .order_by_desc(launch_material::Column::CreatedAt)
        .order_by_desc(launch_material::Column::AgentRunId)
        .limit(INSTANT_RUN_TICKET_LIMIT)
        .all(snapshot)
        .await?;
    let ended = ended_chat_rows(project_id, module_id)
        .filter(agent_run::Column::ClosedAt.is_null())
        .all(snapshot)
        .await?;
    let closed = ended_chat_rows(project_id, module_id)
        .filter(agent_run::Column::ClosedAt.is_not_null())
        .all(snapshot)
        .await?;
    Ok(live
        .into_iter()
        .chain(ended)
        .chain(closed)
        .filter_map(|(material, run)| run.map(|run| ticket(material, run)))
        .collect())
}

/// Every module of the project that ever launched a Conversation, by id.
async fn modules_with_conversations(
    snapshot: &DatabaseTransaction,
    project_id: &str,
) -> Result<Vec<String>, DbErr> {
    launch_material::Entity::find()
        .select_only()
        .column(launch_material::Column::ModuleId)
        .distinct()
        .filter(launch_material::Column::ProjectId.eq(project_id))
        .filter(launch_material::Column::Scope.eq("instant"))
        .order_by_asc(launch_material::Column::ModuleId)
        .into_tuple()
        .all(snapshot)
        .await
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
        module_id: uuid::Uuid::parse_str(&material.module_id)
            .map(|module| module.to_string())
            .unwrap_or(material.module_id),
        agent: run.agent,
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
