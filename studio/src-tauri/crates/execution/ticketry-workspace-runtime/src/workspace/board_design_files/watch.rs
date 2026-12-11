//! Window-independent discovery and materialization for shared board files.

use std::{path::Path, time::Duration};

use sea_orm::DatabaseConnection;
use ticketry_board_sync::{expire_board_design_files, BoardBlobStore};
use ticketry_documents::DocumentsService;

use super::reconcile::reconcile_board_design_files;

const SCAN_INTERVAL: Duration = Duration::from_secs(10);
const EXPIRY_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Run for the lifetime of the backend. A pass is a no-op while this Mac
/// is outside a shared board. Choosing a Module folder starts a pass at
/// once, so its pending files arrive without waiting for the next scan; a
/// scan also picks up peer content received while a ticket was closed.
pub async fn watch_board_design_files(
    database: &DatabaseConnection,
    documents: &DocumentsService,
    data_directory: &Path,
) {
    let blobs = BoardBlobStore::new(data_directory);
    let mut folders = ticketry_work_management::watch_module_folder_changes();
    let mut expiry = tokio::time::interval(EXPIRY_INTERVAL);
    let mut scans = tokio::time::interval(SCAN_INTERVAL);
    expiry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    scans.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = scans.tick() => reconcile(database, documents, &blobs).await,
            changed = folders.changed() => {
                if changed.is_ok() {
                    reconcile(database, documents, &blobs).await;
                    scans.reset();
                }
            }
            _ = expiry.tick() => {
                if let Err(error) = expire_board_design_files(database, &blobs).await {
                    eprintln!("Ticketry could not expire replaced design files: {error}");
                }
            }
        }
    }
}

async fn reconcile(
    database: &DatabaseConnection,
    documents: &DocumentsService,
    blobs: &BoardBlobStore,
) {
    if let Err(error) = reconcile_board_design_files(database, documents, blobs).await {
        eprintln!("Ticketry could not reconcile shared design files: {error}");
    }
}
