//! Last known path-free workspace facts for the local Board Mac.

mod observe;
pub(crate) mod schema;

use std::collections::BTreeMap;

use sea_orm::{
    sea_query::OnConflict, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, IntoActiveModel,
    QueryFilter,
};
use ticketry_entities::{
    BoardModuleFolderPresenceColumn as FolderColumn,
    BoardModuleFolderPresenceEntity as FolderEntity, BoardModuleFolderPresenceModel as Folder,
    BoardWorktreePresenceColumn as TreeColumn, BoardWorktreePresenceEntity as TreeEntity,
    BoardWorktreePresenceModel as Tree,
};

use crate::GitPort;

/// Refresh the local projection after observing Git, before a board link sends changes.
/// An unshared runtime with only clock metadata does not inspect local folders.
pub async fn refresh(database: &DatabaseConnection) -> Result<(), DbErr> {
    let Some(mac_id) = ticketry_board_sync::captured_workspace_owner(database).await? else {
        return Ok(());
    };
    let modules = observe::modules(database).await?;
    let worktrees = observe::worktrees(database).await?;
    let git = GitPort::new();
    let folders_observed = observe::observed_modules(&git, &modules).await;
    let trees_observed = observe::observed_worktrees(&git, &worktrees).await;

    let tx = ticketry_work_management::begin_write(database).await?;
    if ticketry_board_sync::captured_workspace_owner(&tx)
        .await?
        .as_deref()
        != Some(mac_id.as_str())
    {
        return Ok(());
    }
    let latest_modules = observe::modules(&tx).await?;
    let latest_worktrees = observe::worktrees(&tx).await?;
    let origins = observe::origins(&tx).await?;
    let before_folders: BTreeMap<_, _> = FolderEntity::find()
        .filter(FolderColumn::BoardMacId.eq(&mac_id))
        .all(&tx)
        .await?
        .into_iter()
        .map(|row| (row.module_id.clone(), row))
        .collect();
    let before_trees: BTreeMap<_, _> = TreeEntity::find()
        .filter(TreeColumn::BoardMacId.eq(&mac_id))
        .all(&tx)
        .await?
        .into_iter()
        .map(|row| (row.worktree_id.clone(), row))
        .collect();

    for (module_id, observed) in folders_observed {
        if latest_modules.0.get(&module_id) != modules.0.get(&module_id) {
            continue;
        }
        let Some((available, repository_address)) = observed else {
            continue;
        };
        let next = Folder {
            board_mac_id: mac_id.clone(),
            module_id,
            available,
            repository_address,
        };
        if before_folders.get(&next.module_id) != Some(&next) {
            FolderEntity::insert(next.into_active_model())
                .on_conflict(
                    OnConflict::columns([FolderColumn::BoardMacId, FolderColumn::ModuleId])
                        .update_columns([FolderColumn::Available, FolderColumn::RepositoryAddress])
                        .to_owned(),
                )
                .exec_without_returning(&tx)
                .await?;
        }
    }
    for (worktree_id, observed) in trees_observed {
        let row = &worktrees.0[&worktree_id];
        if latest_worktrees.0.get(&worktree_id) != Some(row) {
            continue;
        }
        let Some(head) = observed else {
            continue;
        };
        let next = Tree {
            board_mac_id: mac_id.clone(),
            task_id: row.task_id.clone(),
            module_id: row.module_id.clone(),
            available: head.is_some(),
            branch: head.as_ref().and_then(|head| head.branch.clone()),
            origin: head.as_ref().map(|_| {
                origins
                    .get(&worktree_id)
                    .cloned()
                    .unwrap_or_else(|| "unknown".to_owned())
            }),
            head_commit: head.map(|head| head.commit),
            worktree_id,
        };
        if before_trees.get(&next.worktree_id) != Some(&next) {
            put_tree(&tx, next).await?;
        }
    }

    // Existing remote facts remain untouched. Only this Mac's vanished sources
    // get an explicit absence, so a disconnected peer learns the removal.
    for (_, old) in before_trees {
        if old.available && !latest_worktrees.0.contains_key(&old.worktree_id) {
            put_tree(
                &tx,
                Tree {
                    available: false,
                    branch: None,
                    head_commit: None,
                    origin: None,
                    ..old
                },
            )
            .await?;
        }
    }
    for (_, old) in before_folders {
        if old.available && !latest_modules.0.contains_key(&old.module_id) {
            let mut row = old.into_active_model();
            row.available = sea_orm::ActiveValue::Set(false);
            row.repository_address = sea_orm::ActiveValue::Set(None);
            sea_orm::ActiveModelTrait::update(row, &tx).await?;
        }
    }
    tx.commit().await
}

async fn put_tree(db: &impl sea_orm::ConnectionTrait, row: Tree) -> Result<(), DbErr> {
    TreeEntity::insert(row.into_active_model())
        .on_conflict(
            OnConflict::columns([TreeColumn::BoardMacId, TreeColumn::WorktreeId])
                .update_columns([
                    TreeColumn::TaskId,
                    TreeColumn::ModuleId,
                    TreeColumn::Available,
                    TreeColumn::Branch,
                    TreeColumn::HeadCommit,
                    TreeColumn::Origin,
                ])
                .to_owned(),
        )
        .exec_without_returning(db)
        .await?;
    Ok(())
}
