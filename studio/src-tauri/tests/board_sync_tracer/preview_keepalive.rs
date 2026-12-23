//! Quiet sync rounds keep a Board link inside T3 Preview's idle limit. T3
//! closes a tunnel after 125 s with no bytes in either direction; the round
//! loop must carry traffic well within that, even when nothing changes.
//!
//! These run on the real clock with every duration divided by `SCALE`, so the
//! shipped round interval is still what is checked against the shipped limit.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::DocumentsService;
use tokio::{
    io::{duplex, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    time::{sleep, sleep_until, timeout, Instant},
};

use super::{edit, pair, read, BoardBackend};

/// How much faster than production these tests run.
const SCALE: u32 = 50;
/// T3 Code closes a Preview tunnel after 125 s without traffic.
const IDLE_LIMIT: Duration = Duration::from_millis(125_000 / SCALE as u64);
/// How long the quiet boards run for: more than two idle limits.
const QUIET_PERIOD: Duration = Duration::from_millis(300_000 / SCALE as u64);

#[derive(Debug, PartialEq)]
enum RelayEnd {
    /// The relay saw no bytes for the whole idle limit and closed the link.
    IdleClosed,
    /// One end of the link closed.
    Closed,
}

struct Traffic {
    last: Instant,
    chunks: usize,
    longest_gap: Duration,
}

/// Carry bytes between two link ends as T3's Preview tunnel does, recording
/// the gaps between chunks, and close both ends after the idle limit.
async fn idle_closing_relay(
    left: DuplexStream,
    right: DuplexStream,
    traffic: Arc<Mutex<Traffic>>,
) -> RelayEnd {
    let (left_reader, left_writer) = tokio::io::split(left);
    let (right_reader, right_writer) = tokio::io::split(right);
    let idle = async {
        loop {
            let deadline = traffic.lock().unwrap().last + IDLE_LIMIT;
            sleep_until(deadline).await;
            if traffic.lock().unwrap().last + IDLE_LIMIT <= Instant::now() {
                return RelayEnd::IdleClosed;
            }
        }
    };
    tokio::select! {
        () = pump(left_reader, right_writer, &traffic) => RelayEnd::Closed,
        () = pump(right_reader, left_writer, &traffic) => RelayEnd::Closed,
        end = idle => end,
    }
}

async fn pump(
    mut reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
    traffic: &Mutex<Traffic>,
) {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let Ok(read) = reader.read(&mut buffer).await else {
            return;
        };
        if read == 0 || writer.write_all(&buffer[..read]).await.is_err() {
            return;
        }
        let mut traffic = traffic.lock().unwrap();
        let now = Instant::now();
        traffic.longest_gap = traffic.longest_gap.max(now - traffic.last);
        traffic.last = now;
        traffic.chunks += 1;
    }
}

fn traffic() -> Arc<Mutex<Traffic>> {
    Arc::new(Mutex::new(Traffic {
        last: Instant::now(),
        chunks: 0,
        longest_gap: Duration::ZERO,
    }))
}

async fn run(board: &BoardBackend, peer_mac_id: &str, stream: DuplexStream) -> sea_orm::DbErr {
    let documents = DocumentsService::new(board.database().clone());
    let blobs = BoardBlobStore::new(board.data_directory());
    ticketry_workspace_runtime::run_board_workspace_link(
        board.database(),
        &board.events(),
        &documents,
        &blobs,
        peer_mac_id,
        ticketry_workspace_runtime::BOARD_ROUND_INTERVAL / SCALE,
        stream,
    )
    .await
    .unwrap_err()
}

#[tokio::test]
async fn quiet_sync_rounds_keep_the_link_inside_t3_idle_limit() {
    let (left, right, issue, _) = pair().await;
    for (board, name) in [(&left, "Left Mac"), (&right, "Right Mac")] {
        ticketry_settings::assign_board_person(
            board.database(),
            name,
            ticketry_settings::BoardPersonChoice::new_person(name),
        )
        .await
        .unwrap();
    }
    let (left_stream, left_tunnel) = duplex(64 * 1024);
    let (right_tunnel, right_stream) = duplex(64 * 1024);
    let traffic = traffic();
    let quiet_then_edit = async {
        sleep(QUIET_PERIOD).await;
        edit(&left, &issue, Some("Renamed after a quiet spell"), None).await;
        timeout(Duration::from_secs(12), async {
            while read(&right, &issue).await["name"] != "Renamed after a quiet spell" {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the next round after a quiet spell delivers the change");
    };
    tokio::select! {
        error = run(&left, right.mac_id(), left_stream) => panic!("first Board link failed: {error}"),
        error = run(&right, left.mac_id(), right_stream) => panic!("second Board link failed: {error}"),
        end = idle_closing_relay(left_tunnel, right_tunnel, traffic.clone()) => {
            panic!("the T3 tunnel ended during quiet rounds: {end:?}")
        }
        () = quiet_then_edit => {}
    }

    let traffic = traffic.lock().unwrap();
    assert!(
        traffic.longest_gap < IDLE_LIMIT,
        "the longest silence, {:?}, reached T3's idle limit",
        traffic.longest_gap
    );
    // Sixty rounds, each with bytes both ways; slow rounds on a loaded machine
    // stretch the schedule, so this only proves they kept on.
    assert!(
        traffic.chunks >= 30,
        "only {} chunks crossed",
        traffic.chunks
    );
}

/// The relay's idle limit is real: a link that stops sending is closed.
#[tokio::test]
async fn a_silent_link_is_closed_at_t3_idle_limit() {
    let (mut left, left_tunnel) = duplex(1024);
    let (right_tunnel, mut right) = duplex(1024);
    let started = Instant::now();
    let relay = idle_closing_relay(left_tunnel, right_tunnel, traffic());
    tokio::pin!(relay);
    assert!(
        timeout(IDLE_LIMIT / 2, &mut relay).await.is_err(),
        "the tunnel stays open short of the idle limit"
    );
    assert_eq!(relay.await, RelayEnd::IdleClosed);
    assert!(started.elapsed() >= IDLE_LIMIT);
    let mut byte = [0];
    assert_eq!(left.read(&mut byte).await.unwrap(), 0);
    assert_eq!(right.read(&mut byte).await.unwrap(), 0);
}
