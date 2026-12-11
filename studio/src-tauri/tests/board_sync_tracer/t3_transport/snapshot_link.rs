//! One exchange between two tracer boards carried over two freshly started,
//! linked fake T3 Code servers (CDN-3679). The boards keep whatever pairing
//! their case set up; only the bytes travel through T3. A pair's first
//! exchange enrolls its pair key through the T3 join preview and enrollment;
//! later exchanges reuse the saved pair record, as a restarted Mac does.

use std::time::Duration;

use tempfile::TempDir;
use ticketry_board_link::{EstablishedPair, JoinPreviewPerson};
use tokio::time::timeout;

use super::{
    dial, enroll,
    fake_t3_code::FakeT3Code,
    fixture::{Fixture, Linked},
    LinkStream, LinkedMac, MacRecord, T3Link, BOARD_LINK_PORTS,
};

/// The open T3 link behind one exchange. Closing it signs both hosts out,
/// stops both fake servers and frees the Board listener ports.
pub(crate) struct FakeT3Exchange {
    link: T3Link,
    _credentials: [TempDir; 2],
}

/// Each Mac keeps one T3 environment for every peer: the one its peers saved,
/// or a stable one named after the Mac before its first enrollment.
fn environment(board: &MacRecord, peer: &MacRecord) -> String {
    EstablishedPair::peer_environment(peer.data_directory(), peer.mac_id(), board.mac_id())
        .expect("read the peer's pair record")
        .unwrap_or_else(|| format!("fake-t3-{}", board.mac_id()))
}

/// Dial `left`'s Board listener from `right` through `left`'s fake T3
/// Preview tunnel. Returns the authenticated streams for `left` and `right`.
/// Owned arguments let the caller run this on its own task.
pub(crate) async fn open_exchange(
    left: MacRecord,
    right: MacRecord,
) -> (FakeT3Exchange, Box<dyn LinkStream>, Box<dyn LinkStream>) {
    let (left, right) = (&left, &right);
    // Taken before any deadline: other cases may hold the four ports.
    let ports = BOARD_LINK_PORTS.lock().await;
    let source = FakeT3Code::start(&environment(left, right)).await;
    let destination = FakeT3Code::start(&environment(right, left)).await;
    source.link(&destination);
    let Fixture {
        source: source_server,
        destination: destination_server,
    } = Fixture::of(&source, &destination);
    let credentials = [TempDir::new().unwrap(), TempDir::new().unwrap()];
    let (source_link, joining_link) = timeout(Duration::from_secs(60), async {
        tokio::try_join!(
            Linked::attach_in(credentials[0].path(), source_server),
            Linked::attach_in(credentials[1].path(), destination_server),
        )
    })
    .await
    .expect("both boards sign in to fake T3 Code in time")
    .expect("sign in to fake T3 Code");
    let enrolled =
        EstablishedPair::peer_environment(right.data_directory(), right.mac_id(), left.mac_id())
            .expect("read the pair record")
            .is_some();
    if !enrolled {
        let person = JoinPreviewPerson {
            id: "tracer-person".into(),
            name: "Tracer person".into(),
        };
        timeout(
            Duration::from_secs(30),
            enroll(left, right, &source_link, &joining_link, person),
        )
        .await
        .expect("pair enrollment over fake T3 Code finishes in time")
        .expect("enroll the pair over fake T3 Code");
    }
    let tunnels = source.tunnels();
    let link = T3Link {
        source: source_link,
        joining: joining_link,
        _servers: Some((source, destination)),
        _ports: ports,
    };
    let (left_stream, right_stream) = timeout(Duration::from_secs(30), dial(left, right, &link))
        .await
        .expect("dial over fake T3 Code finishes in time")
        .expect("dial over fake T3 Code");
    let crossed = link._servers.as_ref().map(|(source, _)| source.tunnels());
    assert_eq!(
        crossed,
        Some(tunnels + 1),
        "the exchange crossed the source Mac's T3 Preview tunnel"
    );
    (
        FakeT3Exchange {
            link,
            _credentials: credentials,
        },
        left_stream,
        right_stream,
    )
}

impl FakeT3Exchange {
    pub(crate) async fn close(self) {
        self.link.shutdown().await;
    }
}
