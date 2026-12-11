//! The transport each tracer exchange runs over (CDN-3679). In-memory
//! streams by default. `TICKETRY_TRACER_LINK=fake-t3` carries every exchange
//! that opens here across two linked fake T3 Code servers instead: the T3
//! session check, the pair-key handshake and the Preview tunnel.

use tokio::io::{AsyncRead, AsyncWrite};

use super::{t3_transport, BoardBackend, BoardLink};

pub(super) trait LinkStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> LinkStream for T {}

/// Both ends of one open exchange. Close it once both boards are done.
pub(super) struct Exchange<'a> {
    pub(super) left: Box<dyn LinkStream>,
    pub(super) right: Box<dyn LinkStream>,
    closing: Closing<'a>,
}

enum Closing<'a> {
    Memory(&'a mut BoardLink),
    FakeT3(t3_transport::FakeT3Exchange),
}

/// Whether this run carries exchanges over fake T3 Code.
pub(super) fn over_fake_t3() -> bool {
    match std::env::var("TICKETRY_TRACER_LINK").as_deref() {
        Err(_) | Ok("memory") => false,
        Ok("fake-t3") => true,
        Ok(other) => panic!("TICKETRY_TRACER_LINK is memory or fake-t3, not {other:?}"),
    }
}

/// Open one exchange between two boards. `link` carries it in memory runs.
pub(super) async fn open<'a>(
    left: &BoardBackend,
    right: &BoardBackend,
    link: &'a mut BoardLink,
) -> Exchange<'a> {
    if over_fake_t3() {
        // On its own task: the T3 setup is deep, and some cases' own futures
        // already fill most of the test thread's stack.
        let opening = t3_transport::open_exchange(
            t3_transport::MacRecord::of(left),
            t3_transport::MacRecord::of(right),
        );
        let (closing, left, right) = finish(tokio::spawn(opening)).await;
        // Lets a run count which cases actually crossed a T3 tunnel.
        eprintln!(
            "tracer-link: fake T3 exchange in {}",
            std::thread::current().name().unwrap_or("an unnamed thread")
        );
        Exchange {
            left,
            right,
            closing: Closing::FakeT3(closing),
        }
    } else {
        let (left, right) = link.restore();
        Exchange {
            left: Box::new(left),
            right: Box::new(right),
            closing: Closing::Memory(link),
        }
    }
}

impl Exchange<'_> {
    pub(super) async fn close(self) {
        drop((self.left, self.right));
        match self.closing {
            Closing::Memory(link) => link.cut().await,
            Closing::FakeT3(exchange) => finish(tokio::spawn(exchange.close())).await,
        }
    }
}

/// Await a spawned step, re-raising its panic so the case reports it.
async fn finish<T>(task: tokio::task::JoinHandle<T>) -> T {
    task.await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}
