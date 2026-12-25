//! The workspace portion of a round on an already authenticated Board link.

use std::time::Duration;

use sea_orm::{DatabaseConnection, DbErr};
use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::DocumentsService;
use ticketry_runs::StatusEventRepository;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::Mutex,
};

use crate::{
    answering_during_local_work::answer_during, reconcile_board_design_files,
    refresh_workspace_presence,
};

const ROUND_INTERVAL: Duration = Duration::from_secs(5);

/// Keep one admitted Board link active through regular sync rounds. Empty
/// rounds keep the Preview tunnel active while both boards are quiet. The
/// owner drops the future when sharing stops and reconnects after I/O failure.
///
/// A round looks at local work first and last. The peer closes a link that
/// goes silent, so while that takes long this Mac keeps exchanging.
pub async fn run_board_workspace_link<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    documents: &DocumentsService,
    files: &BoardBlobStore,
    peer_mac_id: &str,
    stream: S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut interval = tokio::time::interval(ROUND_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Never contended: exchanges take turns. The lock lets each one borrow the
    // stream from a plain closure, whose future can move between threads.
    let stream = Mutex::new(stream);
    let exchange = || async {
        let mut stream = stream.lock().await;
        exchange(database, events, files, peer_mac_id, &mut *stream).await
    };
    loop {
        interval.tick().await;
        answer_during(observe_local_work(database, documents, files), &exchange).await?;
        exchange().await?;
        answer_during(reconcile_files(database, documents, files), &exchange).await?;
    }
}

/// Observe offline edits before accepting new peer changes. Materialize
/// received files after their verified bytes and metadata are present.
pub async fn synchronize_board_workspace<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    documents: &DocumentsService,
    files: &BoardBlobStore,
    peer_mac_id: &str,
    stream: &mut S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    observe_local_work(database, documents, files).await?;
    exchange(database, events, files, peer_mac_id, stream).await?;
    reconcile_files(database, documents, files).await
}

async fn observe_local_work(
    database: &DatabaseConnection,
    documents: &DocumentsService,
    files: &BoardBlobStore,
) -> Result<(), DbErr> {
    refresh_workspace_presence(database).await?;
    reconcile_files(database, documents, files).await
}

async fn reconcile_files(
    database: &DatabaseConnection,
    documents: &DocumentsService,
    files: &BoardBlobStore,
) -> Result<(), DbErr> {
    reconcile_board_design_files(database, documents, files)
        .await
        .map_err(DbErr::Custom)
}

async fn exchange<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    files: &BoardBlobStore,
    peer_mac_id: &str,
    stream: &mut S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Err(sync_error) = ticketry_work_management::synchronize_board_with_number_refills(
        database,
        events,
        peer_mac_id,
        stream,
        Some(files),
    )
    .await
    else {
        return Ok(());
    };
    ticketry_work_management::leave_after_lapsed_join(database)
        .await
        .map_err(|leave_error| {
            DbErr::Custom(format!(
                "{sync_error} Failed to leave the expired Board: {leave_error}"
            ))
        })?;
    Err(sync_error)
}
