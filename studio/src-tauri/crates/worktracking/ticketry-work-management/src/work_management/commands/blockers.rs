use crate::work_management::database::begin_write;
use std::collections::{HashMap, HashSet};

use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QuerySelect, QueryTrait, Set,
};

use super::identifiers::database_uuid;
use super::status_facts::{
    record_work_item, stamp, WorkFactRecorder, WorkItemChange, WorkItemIdentity,
};
use super::CommandError;
use ticketry_entities::{issue, issue_blocker, project};

#[derive(Debug, Clone)]
pub enum BlockerChange {
    Replace {
        task_id: String,
        blocked_by_ids: Vec<String>,
    },
    Add {
        task_id: String,
        blocker_id: String,
    },
    Remove {
        task_id: String,
        blocker_id: String,
    },
}

pub async fn replace(
    database: &DatabaseConnection,
    task_id: &str,
    blocked_by_ids: Vec<String>,
) -> Result<String, CommandError> {
    replace_with_facts(database, task_id, blocked_by_ids, None).await
}

pub(crate) async fn replace_with_facts(
    database: &DatabaseConnection,
    task_id: &str,
    blocked_by_ids: Vec<String>,
    facts: Option<&WorkFactRecorder>,
) -> Result<String, CommandError> {
    change_with_facts(
        database,
        BlockerChange::Replace {
            task_id: task_id.to_owned(),
            blocked_by_ids,
        },
        facts,
    )
    .await
}

/// Apply one dependency change after reserving the project writer.
pub async fn change(
    database: &DatabaseConnection,
    change: BlockerChange,
) -> Result<String, CommandError> {
    change_with_facts(database, change, None).await
}

/// Apply one dependency edit and append its ordinary WorkItem fact when composed.
pub async fn change_with_facts(
    database: &DatabaseConnection,
    change: BlockerChange,
    facts: Option<&WorkFactRecorder>,
) -> Result<String, CommandError> {
    let (task_id, requested, additive) = match change {
        BlockerChange::Replace {
            task_id,
            blocked_by_ids,
        } => (task_id, blocked_by_ids, None),
        BlockerChange::Add {
            task_id,
            blocker_id,
        } => (task_id, vec![blocker_id], Some(true)),
        BlockerChange::Remove {
            task_id,
            blocker_id,
        } => (task_id, vec![blocker_id], Some(false)),
    };
    let task_id = database_uuid(&task_id, "task_id")?;
    let requested = requested
        .iter()
        .map(|id| database_uuid(id, "blocked_by_ids"))
        .collect::<Result<Vec<_>, _>>()?;
    let unique = requested.iter().collect::<HashSet<_>>();
    if unique.len() != requested.len() {
        return Err(CommandError::DuplicateBlocker(
            "A blocker may be supplied only once.".to_owned(),
        ));
    }
    if requested.iter().any(|id| id == &task_id) {
        return Err(CommandError::SelfBlocker(
            "An issue cannot block itself.".to_owned(),
        ));
    }

    let transaction = begin_write(database).await?;
    // This is the transaction's first statement: reserve SQLite's writer
    // before any task or edge read so concurrent additive changes serialize.
    let reservation = project::Entity::update_many()
        .col_expr(
            project::Column::StateRevision,
            Expr::col(project::Column::StateRevision),
        )
        .filter(
            project::Column::Id.in_subquery(
                issue::Entity::find()
                    .select_only()
                    .column(issue::Column::ProjectId)
                    .filter(issue::Column::Id.eq(&task_id))
                    .filter(issue::Column::Type.eq("task"))
                    .into_query(),
            ),
        )
        .exec(&transaction)
        .await?;
    if reservation.rows_affected == 0 {
        return Err(CommandError::NotFound("Work item not found.".to_owned()));
    }
    let task = issue::Entity::find_by_id(&task_id)
        .one(&transaction)
        .await?
        .filter(|row| row.r#type == "task")
        .ok_or_else(|| CommandError::NotFound("Work item not found.".to_owned()))?;

    let mut current = issue_blocker::Entity::find()
        .filter(issue_blocker::Column::FromIssueId.eq(&task_id))
        .all(&transaction)
        .await?
        .into_iter()
        .map(|edge| edge.to_issue_id)
        .collect::<Vec<_>>();
    current.sort();
    let persisted = current.clone();
    let mut blocked_by_ids = match additive {
        None => requested,
        Some(true) => {
            if !current.contains(&requested[0]) {
                current.push(requested[0].clone());
            }
            current
        }
        Some(false) => {
            current.retain(|id| id != &requested[0]);
            current
        }
    };
    blocked_by_ids.sort();
    if persisted == blocked_by_ids {
        transaction.commit().await?;
        return Ok(task_id);
    }

    let blockers = issue::Entity::find()
        .filter(issue::Column::Id.is_in(blocked_by_ids.clone()))
        .all(&transaction)
        .await?;
    if blockers.len() != blocked_by_ids.len() || blockers.iter().any(|row| row.r#type != "task") {
        return Err(CommandError::NotFound(
            "One or more blocker work items were not found.".to_owned(),
        ));
    }
    if blockers.iter().any(|row| row.project_id != task.project_id) {
        return Err(CommandError::ForeignScope(
            "Blocker work items must belong to the same project.".to_owned(),
        ));
    }

    let edges = issue_blocker::Entity::find().all(&transaction).await?;
    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    for edge in edges {
        if edge.from_issue_id != task_id {
            graph
                .entry(edge.from_issue_id)
                .or_default()
                .push(edge.to_issue_id);
        }
    }
    graph.insert(task_id.clone(), blocked_by_ids.clone());
    if reaches(&graph, &task_id, &blocked_by_ids) {
        return Err(CommandError::BlockerCycle(
            "That blocker would create a cycle.".to_owned(),
        ));
    }

    let removed = persisted
        .iter()
        .filter(|id| blocked_by_ids.binary_search(id).is_err())
        .cloned()
        .collect::<Vec<_>>();
    if !removed.is_empty() {
        issue_blocker::Entity::delete_many()
            .filter(issue_blocker::Column::FromIssueId.eq(&task_id))
            .filter(issue_blocker::Column::ToIssueId.is_in(removed))
            .exec(&transaction)
            .await?;
    }
    for blocker_id in blocked_by_ids
        .into_iter()
        .filter(|id| persisted.binary_search(id).is_err())
    {
        issue_blocker::ActiveModel {
            id: sea_orm::ActiveValue::NotSet,
            from_issue_id: Set(task_id.clone()),
            to_issue_id: Set(blocker_id),
        }
        .insert(&transaction)
        .await?;
    }
    let revision = super::work_items::next_revision(&transaction, &task.project_id).await?;
    let identity = WorkItemIdentity::of(&task);
    let now = super::timestamp::now();
    let occurred_at = stamp(now);
    let mut active: issue::ActiveModel = task.into();
    active.state_revision = Set(revision);
    active.updated_at = Set(now);
    active.update(&transaction).await?;
    record_work_item(
        facts,
        &transaction,
        identity.fact(WorkItemChange::Updated, revision, &occurred_at),
    )
    .await?;
    transaction.commit().await?;
    if let Some(facts) = facts {
        facts.wake();
    }
    Ok(task_id)
}

pub async fn list(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Vec<String>, CommandError> {
    let task_id = database_uuid(task_id, "task_id")?;
    let mut ids = issue_blocker::Entity::find()
        .filter(issue_blocker::Column::FromIssueId.eq(task_id))
        .all(database)
        .await?
        .into_iter()
        .map(|edge| edge.to_issue_id)
        .collect::<Vec<_>>();
    ids.sort();
    Ok(ids)
}

fn reaches(graph: &HashMap<String, Vec<String>>, target: &str, seeds: &[String]) -> bool {
    let mut frontier = seeds.to_vec();
    let mut visited = HashSet::new();
    while let Some(current) = frontier.pop() {
        if current == target {
            return true;
        }
        if visited.insert(current.clone()) {
            frontier.extend(graph.get(&current).into_iter().flatten().cloned());
        }
    }
    false
}
