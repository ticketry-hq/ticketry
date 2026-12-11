//! Quiet sync rounds keep a Board link inside T3 Preview's idle limit. T3
//! closes a tunnel after 125 s with no bytes in either direction; the round
//! loop must carry traffic well within that, even when nothing changes.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::DocumentsService;
use tokio::{
    io::{duplex, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    task::yield_now,
    time::{advance, sleep_until, timeout, Instant},
};

use super::{edit, pair, read, BoardBackend};

/// T3 Code closes a Preview tunnel after this long without traffic.
const T3_IDLE_LIMIT: Duration = Duration::from_secs(125);
/// Virtual time the quiet boards run for: more than two idle limits.
const QUIET_PERIOD: Duration = Duration::from_secs(300);

#[derive(Debug, PartialEq)]
enum RelayEnd {
    /// The relay saw no bytes for the whole idle limit and closed the link.
    IdleClosed,
    /// One end of the link closed.
    Closed,
}

struct Traffic {
    last: Instant,
    /// Wall-clock time of the last chunk, for pacing the paused clock.
    last_real: std::time::Instant,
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
            let deadline = traffic.lock().unwrap().last + T3_IDLE_LIMIT;
            sleep_until(deadline).await;
            if traffic.lock().unwrap().last + T3_IDLE_LIMIT <= Instant::now() {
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
        traffic.last_real = std::time::Instant::now();
        traffic.chunks += 1;
    }
}

fn traffic() -> Arc<Mutex<Traffic>> {
    Arc::new(Mutex::new(Traffic {
        last: Instant::now(),
        last_real: std::time::Instant::now(),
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
        stream,
    )
    .await
    .unwrap_err()
}

/// Let the database threads finish in real time while the paused clock
/// stands still: at least 25 ms, and until no bytes have crossed for 15 ms.
/// Yielding keeps the runtime busy, so it never auto-advances. The clock
/// still moves while a slow round waits on SQLite between messages, so a
/// loaded machine stretches the measured silences.
async fn settle(traffic: &Mutex<Traffic>) {
    let started = std::time::Instant::now();
    loop {
        let quiet_since = traffic.lock().unwrap().last_real;
        let now = std::time::Instant::now();
        if now >= started + Duration::from_millis(25)
            && now >= quiet_since + Duration::from_millis(15)
        {
            return;
        }
        yield_now().await;
    }
}

/// Move the paused clock in one-second steps, letting each step's rounds run.
async fn pass(duration: Duration, traffic: &Mutex<Traffic>) {
    for _ in 0..duration.as_secs() {
        advance(Duration::from_secs(1)).await;
        settle(traffic).await;
    }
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
    // SQLite answers on its own threads, which do not stop a paused runtime
    // from auto-advancing to the next timer. A task that always yields keeps
    // the runtime busy, so only `advance` moves the clock.
    let busy = tokio::spawn(async {
        loop {
            yield_now().await;
        }
    });
    tokio::time::pause();

    let (left_stream, left_tunnel) = duplex(64 * 1024);
    let (right_tunnel, right_stream) = duplex(64 * 1024);
    let traffic = traffic();
    let quiet_then_edit = async {
        pass(QUIET_PERIOD, &traffic).await;
        edit(&left, &issue, Some("Renamed after a quiet spell"), None).await;
        for _ in 0..30 {
            if read(&right, &issue).await["name"] == "Renamed after a quiet spell" {
                return;
            }
            pass(Duration::from_secs(1), &traffic).await;
        }
        panic!("the next round after a quiet spell delivers the change");
    };
    tokio::select! {
        error = run(&left, right.mac_id(), left_stream) => panic!("first Board link failed: {error}"),
        error = run(&right, left.mac_id(), right_stream) => panic!("second Board link failed: {error}"),
        end = idle_closing_relay(left_tunnel, right_tunnel, traffic.clone()) => {
            panic!("the T3 tunnel ended during quiet rounds: {end:?}")
        }
        () = quiet_then_edit => {}
    }
    busy.abort();

    let traffic = traffic.lock().unwrap();
    assert!(
        traffic.longest_gap < T3_IDLE_LIMIT,
        "the longest silence, {:?}, reached T3's idle limit",
        traffic.longest_gap
    );
    // A round every 5 s over 300 s, each with bytes both ways; slow rounds on
    // a loaded machine stretch the schedule, so this only proves they kept on.
    assert!(
        traffic.chunks >= 30,
        "only {} chunks crossed",
        traffic.chunks
    );
}

/// The relay's idle limit is real: a link that stops sending is closed.
#[tokio::test(start_paused = true)]
async fn a_silent_link_is_closed_at_t3_idle_limit() {
    let (mut left, left_tunnel) = duplex(1024);
    let (right_tunnel, mut right) = duplex(1024);
    let started = Instant::now();
    let relay = idle_closing_relay(left_tunnel, right_tunnel, traffic());
    tokio::pin!(relay);
    assert!(
        timeout(T3_IDLE_LIMIT - Duration::from_secs(1), &mut relay)
            .await
            .is_err(),
        "the tunnel stays open short of the idle limit"
    );
    assert_eq!(relay.await, RelayEnd::IdleClosed);
    assert_eq!(started.elapsed(), T3_IDLE_LIMIT);
    let mut byte = [0];
    assert_eq!(left.read(&mut byte).await.unwrap(), 0);
    assert_eq!(right.read(&mut byte).await.unwrap(), 0);
}
