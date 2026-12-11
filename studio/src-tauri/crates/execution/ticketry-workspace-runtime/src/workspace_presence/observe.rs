use std::{collections::BTreeMap, path::Path, time::Duration};

use sea_orm::{ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QuerySelect};
use ticketry_entities::{issue, issue_type, module_link, operation, worktree};

use crate::worktree::status::{registry, GitPort, RunOptions};
use crate::WorkspaceOperationKind;

const PROBE: RunOptions = RunOptions {
    max_output_bytes: 64 * 1024,
    timeout: Duration::from_secs(3),
};

#[derive(PartialEq, Eq)]
pub(super) struct Worktrees(pub BTreeMap<String, worktree::Model>);

#[derive(PartialEq, Eq)]
pub(super) struct Modules(pub BTreeMap<String, Option<String>>);

pub(super) async fn modules(db: &impl ConnectionTrait) -> Result<Modules, DbErr> {
    let mut modules: BTreeMap<String, Option<String>> = issue::Entity::find()
        .inner_join(issue_type::Entity)
        .filter(issue_type::Column::Level.eq("module"))
        .select_only()
        .column(issue::Column::Id)
        .into_tuple::<String>()
        .all(db)
        .await?
        .into_iter()
        .map(|id| (id, None))
        .collect();
    for link in module_link::Entity::find().all(db).await? {
        if let Some(path) = modules.get_mut(&link.module_id) {
            *path = Some(link.path);
        }
    }
    Ok(Modules(modules))
}

pub(super) async fn worktrees(db: &impl ConnectionTrait) -> Result<Worktrees, DbErr> {
    Ok(Worktrees(
        worktree::Entity::find()
            .all(db)
            .await?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect(),
    ))
}

pub(super) async fn origins(db: &impl ConnectionTrait) -> Result<BTreeMap<String, String>, DbErr> {
    let receipts = operation::Entity::find()
        .filter(operation::Column::Kind.eq(WorkspaceOperationKind::WorktreeCreate.code()))
        .filter(operation::Column::State.eq("applied"))
        .select_only()
        .column(operation::Column::ResultSummary)
        .into_tuple::<Option<String>>()
        .all(db)
        .await?;
    Ok(receipts
        .into_iter()
        .flatten()
        .filter_map(|receipt| {
            let result: serde_json::Value = serde_json::from_str(&receipt).ok()?;
            let id = result.get("worktreeId")?.as_str()?.to_owned();
            let origin = match (
                result.get("origin").and_then(|origin| origin.as_str()),
                result.get("adopted").and_then(|value| value.as_bool()),
            ) {
                (Some("t3"), Some(true)) => "t3",
                (_, Some(false)) => "ticketry",
                _ => return None,
            };
            Some((id, origin.to_owned()))
        })
        .collect())
}

/// None means unreadable, not that the linked folder is absent.
fn folder(path: &str) -> Option<bool> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return None;
    }
    match path.metadata() {
        Ok(metadata) => Some(metadata.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// No checkout path, including a Git diagnostic, reaches a presence row.
pub(super) async fn observed_modules(
    git: &GitPort,
    modules: &Modules,
) -> BTreeMap<String, Option<(bool, Option<String>)>> {
    let mut observed = BTreeMap::new();
    for (id, linked) in &modules.0 {
        let fact = match linked.as_deref() {
            None => Some((false, None)),
            Some(path) => match folder(path) {
                Some(true) => {
                    let remote = git
                        .run_with_exit_code(
                            &["config", "--get", "remote.origin.url"],
                            Path::new(path),
                            PROBE,
                        )
                        .await;
                    match remote {
                        Ok((_, Some(1))) => Some((true, None)),
                        Ok((remote, Some(0)))
                            if !remote.stdout_truncated && remote.stdout_valid_utf8 =>
                        {
                            Some((
                                true,
                                ticketry_board_sync::board_repository_address(
                                    remote.trimmed_stdout(),
                                ),
                            ))
                        }
                        _ => None,
                    }
                }
                Some(false) => Some((false, None)),
                None => None,
            },
        };
        observed.insert(id.clone(), fact);
    }
    observed
}

pub(super) struct Head {
    pub branch: Option<String>,
    pub commit: String,
}

/// None for unreadable; Some(None) proves the checkout is gone.
pub(super) async fn observed_worktrees(
    git: &GitPort,
    worktrees: &Worktrees,
) -> BTreeMap<String, Option<Option<Head>>> {
    let mut observed = BTreeMap::new();
    let mut repositories = BTreeMap::new();
    for (id, row) in &worktrees.0 {
        let fact = match folder(&row.path) {
            Some(true) => {
                if !repositories.contains_key(&row.repo_root) {
                    let checkouts = registry::checkouts_with(git, Path::new(&row.repo_root), PROBE)
                        .await
                        .ok();
                    repositories.insert(row.repo_root.clone(), checkouts);
                }
                repositories[&row.repo_root].as_ref().and_then(|checkouts| {
                    match checkouts
                        .iter()
                        .find(|checkout| registry::same_path(&checkout.path, Path::new(&row.path)))
                    {
                        Some(checkout) => Some(Some(Head {
                            branch: checkout.branch.clone(),
                            commit: checkout.head.as_ref()?.clone(),
                        })),
                        None => Some(None),
                    }
                })
            }
            Some(false) => Some(None),
            None => None,
        };
        observed.insert(id.clone(), fact);
    }
    observed
}
