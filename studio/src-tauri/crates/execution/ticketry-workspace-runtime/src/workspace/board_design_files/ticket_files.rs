//! Reconcile one ticket's shared file versions with its design root on this
//! Mac, then keep its document registry current.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_board_sync::{board_design_file_id, valid_board_relative_path};
use ticketry_documents::{is_document_path, list_for_task, TaskRegistryScope};
use ticketry_entities::{BoardDesignFileColumn, BoardDesignFileEntity};

use super::{
    capture::{capture, LocalVersion},
    file_decision::{decide, BoardDesignFile, FileDecision, Recorded},
    local_files::{discovered, observe, read_again, Observation},
    materialization::{directory_chain_is_local, materialize, Materialization},
    observations::{record_declined, record_observed},
    reconcile::{ModuleFolder, Pass},
};

/// One ticket's design root, as every path in it sees it.
struct TicketRoot<'a> {
    scope: &'a TaskRegistryScope,
    root: &'a Path,
    identity: &'a str,
    directory_present: bool,
}

#[derive(Default)]
struct PathOutcome {
    written: bool,
    unchanged_document: bool,
}

pub(super) async fn reconcile_ticket(
    pass: &Pass<'_>,
    module: &ModuleFolder,
    scope: TaskRegistryScope,
    root: &Path,
) -> Result<(), String> {
    let Some(identity) = root.to_str() else {
        return Ok(());
    };
    let versions = BoardDesignFileEntity::find()
        .filter(BoardDesignFileColumn::TaskId.eq(&scope.task_id))
        .all(pass.database)
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|row| (row.relative_path.clone(), row))
        .collect::<BTreeMap<_, _>>();
    let mut paths = versions.keys().cloned().collect::<BTreeSet<_>>();
    let directory_present = root.is_dir();
    if directory_present {
        discovered(root, root, &mut paths);
    }
    let ticket = TicketRoot {
        scope: &scope,
        root,
        identity,
        directory_present,
    };
    let mut written = false;
    let mut has_unchanged_document = false;
    for path in paths {
        let outcome = reconcile_path(pass, module, &ticket, &path, versions.get(&path)).await?;
        written |= outcome.written;
        has_unchanged_document |= outcome.unchanged_document;
    }
    if written || (has_unchanged_document && !registered(pass, &scope, root).await?) {
        pass.documents
            .refresh_task(scope)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A physical ticket delete removes the local registry, but the restored
/// ticket can still have unchanged files in the same root.
async fn registered(
    pass: &Pass<'_>,
    scope: &TaskRegistryScope,
    root: &Path,
) -> Result<bool, String> {
    Ok(list_for_task(pass.database, &scope.task_id)
        .await
        .map_err(|error| error.to_string())?
        .iter()
        .any(|document| Path::new(&document.root_dir) == root))
}

async fn reconcile_path(
    pass: &Pass<'_>,
    module: &ModuleFolder,
    ticket: &TicketRoot<'_>,
    path: &str,
    version: Option<&BoardDesignFile>,
) -> Result<PathOutcome, String> {
    let skip = Ok(PathOutcome::default());
    let full_path = ticket.root.join(path);
    if !valid_board_relative_path(path) || !eligible(module, &full_path) {
        return skip;
    }
    let Some(id) = board_design_file_id(&ticket.scope.task_id, path) else {
        return skip;
    };
    let registers_as_document = is_document_path(&full_path);
    let root = ticket.root.to_owned();
    let observed = match tokio::task::spawn_blocking(move || observe(&root, &full_path)).await {
        Ok(Ok(observed)) => observed,
        Ok(Err(error)) => {
            eprintln!("Ticketry could not read shared design file {path}: {error}");
            return skip;
        }
        Err(error) => return Err(error.to_string()),
    };
    let (current, bytes) = match &observed {
        Observation::File { digest, bytes } => (Some(digest.as_str()), bytes.as_deref()),
        Observation::Absent => (None, None),
        Observation::Oversized(size) => {
            if let Some(project) = ticket.scope.project_id.as_deref() {
                super::oversized::record(
                    pass.database,
                    &pass.actor,
                    project,
                    &ticket.scope.task_id,
                    path,
                    *size,
                )
                .await
                .map_err(|error| error.to_string())?;
            }
            return skip;
        }
        Observation::Unavailable => return skip,
    };
    let recorded = version.map(Recorded::from);
    let shared = recorded.and_then(|row| row.shared);
    let written = match decide(
        recorded.as_ref(),
        ticket.identity,
        ticket.directory_present,
        current,
    ) {
        FileDecision::Agreed { record } => {
            if record {
                record_observed(pass.database, &id, ticket.identity, current).await?;
            }
            return Ok(PathOutcome {
                written: record,
                unchanged_document: current.is_some() && registers_as_document,
            });
        }
        FileDecision::KeepDeclined => {
            return Ok(PathOutcome {
                written: false,
                unchanged_document: current.is_some() && registers_as_document,
            });
        }
        FileDecision::Decline => {
            // The kept copy is this root's document from now on.
            if let Some(kept) = current {
                record_declined(pass.database, &id, ticket.identity, kept, shared).await?;
            }
            true
        }
        FileDecision::Capture => {
            let reread = match current {
                Some(digest) if bytes.is_none() => {
                    let Some(bytes) = remembered_bytes(ticket.root, path, digest).await? else {
                        return skip;
                    };
                    Some(bytes)
                }
                _ => None,
            };
            let version = LocalVersion {
                scope: ticket.scope,
                id: &id,
                path,
                root: ticket.identity,
                directory_present: ticket.directory_present,
                digest: current,
                bytes: bytes.or(reread.as_deref()),
            };
            capture(pass.database, &pass.actor, pass.blobs, version).await?
        }
        FileDecision::Materialize { previous } => {
            apply_shared(pass, module, ticket, path, &id, previous, shared).await?
        }
    };
    Ok(PathOutcome {
        written,
        unchanged_document: false,
    })
}

/// The content behind a remembered digest. `None` leaves a file that changed
/// in the meantime for the next pass.
async fn remembered_bytes(
    root: &Path,
    path: &str,
    remembered: &str,
) -> Result<Option<Vec<u8>>, String> {
    let (root, full_path) = (root.to_owned(), root.join(path));
    let observed = tokio::task::spawn_blocking(move || read_again(&root, &full_path))
        .await
        .map_err(|error| error.to_string())?;
    Ok(match observed {
        Ok(Observation::File { digest, bytes }) if digest == remembered => bytes,
        Ok(_) => None,
        Err(error) => {
            eprintln!("Ticketry could not read shared design file {path}: {error}");
            None
        }
    })
}

/// Git-tracked files and paths that leave the Module folder stay out.
fn eligible(module: &ModuleFolder, full_path: &Path) -> bool {
    let Ok(relative_to_module) = full_path.strip_prefix(&module.folder) else {
        return false;
    };
    !module.tracked.contains(relative_to_module)
        && full_path
            .parent()
            .is_some_and(|directory| directory_chain_is_local(&module.folder, directory))
}

/// Write the board's version over the file last observed here.
async fn apply_shared(
    pass: &Pass<'_>,
    module: &ModuleFolder,
    ticket: &TicketRoot<'_>,
    path: &str,
    id: &str,
    previous: Option<&str>,
    shared: Option<&str>,
) -> Result<bool, String> {
    let bytes = match shared {
        Some(digest) => match pass.blobs.read(digest) {
            Ok(bytes) => Some(bytes),
            Err(_) => return Ok(false),
        },
        None => None,
    };
    match materialize(
        &module.folder,
        ticket.root,
        path,
        previous,
        bytes.as_deref(),
    ) {
        Ok(Materialization::LocalEdit { .. }) => Ok(false),
        Ok(Materialization::Unchanged | Materialization::Applied) => {
            record_observed(pass.database, id, ticket.identity, shared).await?;
            Ok(true)
        }
        Err(error) => {
            eprintln!("Ticketry could not materialize shared design file {path}: {error}");
            Ok(false)
        }
    }
}
