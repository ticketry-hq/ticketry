//! What one ticket's design root holds, observed in batches.
//!
//! One ticket can share thousands of files and every pass looks at each of
//! them, so a batch shares one trip to a blocking thread.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use ticketry_board_sync::valid_board_relative_path;

use super::{
    local_files::{discovered, observe, Observation},
    materialization::directory_chain_is_local,
    reconcile::ModuleFolder,
};

/// Small enough that a file is acted on soon after it was observed.
pub(super) const BATCH: usize = 256;

/// Whether the root is a directory, and every path shared or found under it.
pub(super) async fn list(
    root: &Path,
    shared: BTreeSet<String>,
) -> Result<(bool, Vec<String>), String> {
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut paths = shared;
        let directory_present = root.is_dir();
        if directory_present {
            discovered(&root, &root, &mut paths);
        }
        (directory_present, paths.into_iter().collect())
    })
    .await
    .map_err(|error| error.to_string())
}

/// Observe the paths that may be shared; the others are left out.
pub(super) async fn observe_batch(
    module: &ModuleFolder,
    root: &Path,
    paths: Vec<String>,
) -> Result<Vec<(String, Observation)>, String> {
    let (module, root) = (module.clone(), root.to_owned());
    tokio::task::spawn_blocking(move || {
        let mut local_directories = HashMap::new();
        paths
            .into_iter()
            .filter_map(|path| {
                let full_path = root.join(&path);
                if !valid_board_relative_path(&path)
                    || !eligible(&module, &full_path, &mut local_directories)
                {
                    return None;
                }
                match observe(&root, &full_path) {
                    Ok(observed) => Some((path, observed)),
                    Err(error) => {
                        eprintln!("Ticketry could not read shared design file {path}: {error}");
                        None
                    }
                }
            })
            .collect()
    })
    .await
    .map_err(|error| error.to_string())
}

/// Git-tracked files and paths that leave the Module folder stay out.
fn eligible(
    module: &ModuleFolder,
    full_path: &Path,
    local_directories: &mut HashMap<PathBuf, bool>,
) -> bool {
    let Ok(relative_to_module) = full_path.strip_prefix(&module.folder) else {
        return false;
    };
    if module.tracked.contains(relative_to_module) {
        return false;
    }
    let Some(directory) = full_path.parent() else {
        return false;
    };
    if let Some(local) = local_directories.get(directory) {
        return *local;
    }
    let local = directory_chain_is_local(&module.folder, directory);
    local_directories.insert(directory.to_owned(), local);
    local
}
