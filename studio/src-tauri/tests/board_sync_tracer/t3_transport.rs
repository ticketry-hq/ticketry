//! Join and ongoing synchronization through T3 Code: over two linked fake
//! T3 Code servers by default, and over two disposable real servers opt-in.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use ticketry_board_link::{AcceptedBoardLink, EstablishedPair, JoinPreview, JoinPreviewPerson};
use ticketry_board_sync::{read_board_join_offer, synchronize, write_board_join_offer};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, join_shared_board, prepare_board_join_offer, BoardJoinOffer,
    JoinBoardRequest,
};
use tokio::{
    sync::{Mutex, MutexGuard},
    time::timeout,
};

use super::{baseline, edit, link_choice::LinkStream, read, BoardBackend};

#[path = "t3_transport/fake_t3_code.rs"]
mod fake_t3_code;
#[path = "t3_transport/fixture.rs"]
mod fixture;
#[path = "t3_transport/snapshot_link.rs"]
mod snapshot_link;
pub(super) use snapshot_link::{open_exchange, FakeT3Exchange};
use fake_t3_code::FakeT3Code;
use fixture::{Fixture, Linked};

/// Each link needs two of the four fixed Board listener ports, so cases that
/// bind them run one at a time within this binary.
static BOARD_LINK_PORTS: Mutex<()> = Mutex::const_new(());

/// What a T3 link needs of a Mac: its data directory, where pair records
/// live, and its Mac identity.
pub(super) trait LinkedMac: Sync {
    fn data_directory(&self) -> &Path;
    fn mac_id(&self) -> &str;
}

impl LinkedMac for BoardBackend {
    fn data_directory(&self) -> &Path {
        BoardBackend::data_directory(self)
    }
    fn mac_id(&self) -> &str {
        BoardBackend::mac_id(self)
    }
}

/// An owned copy of a board's link identity, so a link can be opened on its
/// own task instead of inside a case's already deep future.
pub(super) struct MacRecord {
    directory: PathBuf,
    mac_id: String,
}

impl MacRecord {
    pub(super) fn of(board: &BoardBackend) -> Self {
        Self {
            directory: board.data_directory().to_owned(),
            mac_id: board.mac_id().to_owned(),
        }
    }
}

impl LinkedMac for MacRecord {
    fn data_directory(&self) -> &Path {
        &self.directory
    }
    fn mac_id(&self) -> &str {
        &self.mac_id
    }
}

/// A joined pair's T3 Code link: the joining Mac dials the source Mac's
/// listener through the source's T3 Preview tunnel for every sync.
pub(super) struct T3Link {
    source: Linked,
    joining: Linked,
    _servers: Option<(FakeT3Code, FakeT3Code)>,
    _ports: MutexGuard<'static, ()>,
}

/// Two boards joined over two linked fake T3 Code servers, with the shared
/// ticket and project.
pub(super) async fn pair_over_fake_t3() -> (BoardBackend, BoardBackend, String, String, T3Link) {
    let source = FakeT3Code::start("fake-source-environment").await;
    let destination = FakeT3Code::start("fake-joining-environment").await;
    source.link(&destination);
    let fixture = Fixture::of(&source, &destination);
    let (left, right, ticket, project, mut link) = timeout(Duration::from_secs(60), join(fixture))
        .await
        .expect("joining over fake T3 Code exceeded its deadline")
        .expect("join over fake T3 Code");
    link._servers = Some((source, destination));
    (left, right, ticket, project, link)
}

impl T3Link {
    /// One bounded sync exchange over a freshly dialled Preview tunnel.
    pub(super) async fn sync(&self, left: &BoardBackend, right: &BoardBackend) {
        let tunnels = || self._servers.as_ref().map(|(source, _)| source.tunnels());
        let before = tunnels();
        timeout(Duration::from_secs(30), replicate(left, right, self))
            .await
            .expect("both boards finish a bounded sync exchange over T3 Code")
            .expect("sync over T3 Code");
        assert_eq!(
            tunnels(),
            before.map(|count| count + 1),
            "the sync crossed the source Mac's T3 Preview tunnel"
        );
    }

    async fn shutdown(self) {
        tokio::join!(self.source.host.shutdown(), self.joining.host.shutdown());
    }
}

#[tokio::test]
#[ignore = "requires two disposable linked T3 standalone servers and their private fixture file"]
async fn confirms_join_and_replicates_both_ways_over_t3_preview() {
    timeout(
        Duration::from_secs(90),
        prove_board_transport(Fixture::read()),
    )
    .await
    .expect("disposable T3 Board fixture exceeded its deadline")
    .expect("authenticated Board transport");
}

#[tokio::test]
async fn confirms_join_and_replicates_both_ways_over_fake_t3_code() {
    let source = FakeT3Code::start("fake-source-environment").await;
    let destination = FakeT3Code::start("fake-joining-environment").await;
    source.link(&destination);
    timeout(
        Duration::from_secs(90),
        prove_board_transport(Fixture::of(&source, &destination)),
    )
    .await
    .expect("fake T3 Board fixture exceeded its deadline")
    .expect("authenticated Board transport");
}

async fn prove_board_transport(fixture: Fixture) -> io::Result<()> {
    let (left, right, shared_ticket, _, link) = join(fixture).await?;
    edit(
        &left,
        &shared_ticket,
        Some("Written on scratch source"),
        None,
    )
    .await;
    edit(
        &right,
        &shared_ticket,
        None,
        Some("Written on scratch joining Mac"),
    )
    .await;
    replicate(&left, &right, &link).await?;
    for board in [&left, &right] {
        let ticket = read(board, &shared_ticket).await;
        assert_eq!(ticket["name"], "Written on scratch source");
        assert_eq!(ticket["description"], "Written on scratch joining Mac");
    }
    link.shutdown().await;
    Ok(())
}

async fn join(
    fixture: Fixture,
) -> io::Result<(BoardBackend, BoardBackend, String, String, T3Link)> {
    let Fixture {
        source,
        destination,
    } = fixture;
    let ports = BOARD_LINK_PORTS.lock().await;
    let (left, shared_ticket, project) = baseline().await;
    let (right, previous_ticket, _) = baseline().await;
    assert_ne!(previous_ticket, shared_ticket);
    let source_actor = activate_board_sharing(
        left.database(),
        "Scratch source Mac",
        BoardPersonChoice::new_person("Scratch person"),
    )
    .await
    .map_err(io::Error::other)?;
    assert_eq!(source_actor.mac_id, left.mac_id());
    let (source, joining) = tokio::try_join!(
        Linked::attach(&left, source),
        Linked::attach(&right, destination),
    )?;
    assert_ne!(source.listener.port()?, joining.listener.port()?);

    let person = JoinPreviewPerson {
        id: source_actor.person_id.clone(),
        name: source_actor.person_name.clone(),
    };
    let (preview, (recipient, mut source_stream), (peer, mut joining_stream)) =
        enroll(&left, &right, &source, &joining, person).await?;
    assert_eq!(preview.people.len(), 1);
    assert_eq!(preview.people[0].id, source_actor.person_id);
    assert_eq!(preview.people[0].name, source_actor.person_name);
    assert_eq!(recipient, right.mac_id());
    assert_eq!(peer, left.mac_id());
    let serve_offer = async {
        let offer = prepare_board_join_offer(left.database(), &recipient, &recipient)
            .await
            .map_err(io::Error::other)?;
        write_board_join_offer(&mut source_stream, &offer)
            .await
            .map_err(io::Error::other)
    };
    let read_offer = async {
        let offer: BoardJoinOffer = read_board_join_offer(&mut joining_stream)
            .await
            .map_err(io::Error::other)?;
        let join = join_shared_board(
            right.database(),
            JoinBoardRequest {
                data_directory: right.data_directory(),
                joining_mac_id: right.mac_id(),
                authenticated_peer: &peer,
                snapshot: &offer.snapshot,
                numbers: &offer.numbers,
                mac_name: "Scratch joining Mac",
                accepts_remote_launches: None,
                pending_work: &crate::board_backend::AppJoinQuiescence,
                person: BoardPersonChoice::Existing(source_actor.person_id),
            },
        )
        .await
        .map_err(io::Error::other)?;
        assert_eq!(join.local_mac.mac_id, right.mac_id());
        assert!(join.backup.is_file());
        Ok(())
    };
    tokio::try_join!(serve_offer, read_offer)?;
    assert_eq!(read(&right, &shared_ticket).await["name"], "Original");
    let destination_rows = right
        .graphql(
            "{ worktrackerIssue { nodes { id } } }",
            serde_json::json!({}),
        )
        .await;
    assert!(destination_rows["errors"].is_null());
    assert!(!destination_rows["data"]["worktrackerIssue"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["id"] == previous_ticket));
    let link = T3Link {
        source,
        joining,
        _servers: None,
        _ports: ports,
    };
    Ok((left, right, shared_ticket, project, link))
}

/// T3 enrollment alone: the join preview, then the pair-key enrollment that
/// leaves a private pair record on both Macs. Returns each side's enrolled
/// stream with the Mac it authenticated.
async fn enroll(
    left: &impl LinkedMac,
    right: &impl LinkedMac,
    source: &Linked,
    joining: &Linked,
    person: JoinPreviewPerson,
) -> io::Result<(JoinPreview, (String, Box<dyn LinkStream>), (String, Box<dyn LinkStream>))> {
    let tickets = joining.tickets(&source.environment).await?;
    let (preview, served, ()) = tokio::try_join!(
        JoinPreview::request(
            right.mac_id(),
            &joining.environment,
            &source.environment,
            tickets,
            source.listener.port()?,
            &joining.attempts,
        ),
        source.accept_from(left, right, joining, Some(person)),
        joining.answer_reverse_challenge(),
    )?;
    assert!(matches!(served, AcceptedBoardLink::PreviewSent));
    assert_eq!(preview.source_mac_id, left.mac_id());
    assert!(
        EstablishedPair::peer_environment(right.data_directory(), right.mac_id(), left.mac_id())?
            .is_none()
    );

    let tickets = joining.tickets(&source.environment).await?;
    let accept = async {
        match source.accept_from(left, right, joining, None).await? {
            AcceptedBoardLink::Enrollment(link) => {
                let (peer, stream) = link.into_parts();
                Ok((peer, Box::new(stream) as Box<dyn LinkStream>))
            }
            _ => Err(io::Error::other("expected the confirmed Board enrollment")),
        }
    };
    let dial = async {
        EstablishedPair::enroll_preview(
            right.data_directory(),
            right.mac_id().to_owned(),
            preview.source_mac_id.clone(),
            &joining.environment,
            &source.environment,
            tickets,
            source.listener.port()?,
            &joining.attempts,
        )
        .await
        .map(|link| {
            let (peer, stream) = link.into_parts();
            (peer, Box::new(stream) as Box<dyn LinkStream>)
        })
    };
    let (served, dialled, ()) = tokio::try_join!(accept, dial, joining.answer_reverse_challenge())?;
    Ok((preview, served, dialled))
}

/// Dial the source Mac's listener through its T3 Preview tunnel with the
/// saved pair key. Returns the source's stream, then the joining Mac's.
async fn dial(
    left: &impl LinkedMac,
    right: &impl LinkedMac,
    link: &T3Link,
) -> io::Result<(Box<dyn LinkStream>, Box<dyn LinkStream>)> {
    let T3Link {
        source, joining, ..
    } = link;
    let saved_environment =
        EstablishedPair::peer_environment(right.data_directory(), right.mac_id(), left.mac_id())?
            .expect("joining Mac saved the authenticated source environment");
    assert_eq!(saved_environment, source.environment);
    assert_eq!(
        EstablishedPair::peer_environment(left.data_directory(), left.mac_id(), right.mac_id())?
            .as_deref(),
        Some(joining.environment.as_str()),
    );
    let pair = EstablishedPair::load(
        right.data_directory(),
        right.mac_id().to_owned(),
        left.mac_id().to_owned(),
        &saved_environment,
    )?
    .expect("joining Mac persisted the enrolled key");
    let tickets = joining.tickets(&saved_environment).await?;
    let incoming = async {
        source
            .listener
            .accept()
            .await?
            .admit()
            .await?
            .accept_enrolled(left.data_directory(), left.mac_id().to_owned())
            .await
    };
    let (left_link, right_link) = tokio::try_join!(
        incoming,
        pair.dial_preview(tickets, source.listener.port()?, &joining.environment),
    )?;
    let (left_peer, left_stream) = left_link.into_parts();
    let (right_peer, right_stream) = right_link.into_parts();
    assert_eq!(left_peer, right.mac_id());
    assert_eq!(right_peer, left.mac_id());
    Ok((Box::new(left_stream), Box::new(right_stream)))
}

async fn replicate(left: &BoardBackend, right: &BoardBackend, link: &T3Link) -> io::Result<()> {
    let (mut left_stream, mut right_stream) = dial(left, right, link).await?;
    let (left_peer, right_peer) = (right.mac_id(), left.mac_id());
    let (left_events, right_events) = (left.events(), right.events());
    tokio::try_join!(
        synchronize(left.database(), &left_events, left_peer, &mut left_stream),
        synchronize(right.database(), &right_events, right_peer, &mut right_stream),
    )
    .map_err(io::Error::other)?;
    Ok(())
}
