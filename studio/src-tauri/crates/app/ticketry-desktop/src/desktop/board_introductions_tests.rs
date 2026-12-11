use std::{fs, io::ErrorKind, os::unix::fs::PermissionsExt, path::Path};

use ticketry_board_link::{BoardPeerIdentity, EstablishedPair};

use super::{
    completed, folder, pending, record_path, remember, BoardIntroductionOffer, IntroductionIdentity,
};

const ISSUER: BoardPeerIdentity<'_> = BoardPeerIdentity {
    mac_id: "issuer",
    environment_id: "issuer-t3",
};
const RECIPIENT: BoardPeerIdentity<'_> = BoardPeerIdentity {
    mac_id: "recipient",
    environment_id: "recipient-t3",
};
const CANDIDATE: BoardPeerIdentity<'_> = BoardPeerIdentity {
    mac_id: "candidate",
    environment_id: "candidate-t3",
};

fn identity(peer: BoardPeerIdentity<'_>) -> IntroductionIdentity {
    IntroductionIdentity {
        mac_id: peer.mac_id.into(),
        environment_id: peer.environment_id.into(),
    }
}

fn pair(data_dir: &Path, local: BoardPeerIdentity<'_>, paired: BoardPeerIdentity<'_>, key: u8) {
    EstablishedPair::new(local.mac_id.into(), paired.mac_id.into(), [key; 32].into())
        .unwrap()
        .store(data_dir, paired.environment_id)
        .unwrap();
}

fn offer(data_dir: &Path) -> BoardIntroductionOffer {
    let issuer = tempfile::tempdir().unwrap();
    pair(issuer.path(), ISSUER, RECIPIENT, 7);
    pair(issuer.path(), ISSUER, CANDIDATE, 9);
    pair(data_dir, CANDIDATE, ISSUER, 9);
    BoardIntroductionOffer {
        issuer: identity(ISSUER),
        recipient: identity(RECIPIENT),
        candidate: identity(CANDIDATE),
        recipient_tag: EstablishedPair::issue_introduction(
            issuer.path(),
            ISSUER,
            RECIPIENT,
            CANDIDATE,
        )
        .unwrap(),
        candidate_tag: EstablishedPair::issue_introduction(
            issuer.path(),
            ISSUER,
            CANDIDATE,
            RECIPIENT,
        )
        .unwrap(),
    }
}

#[test]
fn pending_intro_is_private_retryable_and_scoped_to_one_incarnation() {
    let fixture = tempfile::tempdir().unwrap();
    let data = fixture.path();
    let enrollment = offer(data);
    remember(data, ISSUER, CANDIDATE, std::slice::from_ref(&enrollment)).unwrap();
    remember(data, ISSUER, CANDIDATE, std::slice::from_ref(&enrollment)).unwrap();
    let private_folder = folder(data, CANDIDATE.mac_id).unwrap();
    let record = record_path(&private_folder, RECIPIENT.mac_id).unwrap();
    assert_eq!(
        fs::metadata(private_folder).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(record).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(
        pending(data, CANDIDATE.mac_id, RECIPIENT.mac_id)
            .unwrap()
            .as_ref()
            == Some(&enrollment)
    );
    assert!(pending(data, "new-candidate", RECIPIENT.mac_id)
        .unwrap()
        .is_none());
    completed(data, CANDIDATE.mac_id, RECIPIENT.mac_id).unwrap();
    assert!(pending(data, CANDIDATE.mac_id, RECIPIENT.mac_id)
        .unwrap()
        .is_none());
}

#[test]
fn stale_or_tampered_intro_cannot_replace_a_pending_record() {
    let fixture = tempfile::tempdir().unwrap();
    let data = fixture.path();
    let mut enrollment = offer(data);
    let real_tag = enrollment.candidate_tag;
    enrollment.candidate_tag[0] ^= 1;
    assert_eq!(
        remember(data, ISSUER, CANDIDATE, std::slice::from_ref(&enrollment))
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert!(pending(data, CANDIDATE.mac_id, RECIPIENT.mac_id)
        .unwrap()
        .is_none());

    enrollment.candidate_tag = real_tag;
    remember(data, ISSUER, CANDIDATE, std::slice::from_ref(&enrollment)).unwrap();
    let original_tag = enrollment.recipient_tag;
    enrollment.recipient_tag[0] ^= 1;
    assert_eq!(
        remember(data, ISSUER, CANDIDATE, std::slice::from_ref(&enrollment))
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        pending(data, CANDIDATE.mac_id, RECIPIENT.mac_id)
            .unwrap()
            .unwrap()
            .recipient_tag,
        original_tag
    );

    let private_folder = folder(data, CANDIDATE.mac_id).unwrap();
    let record = record_path(&private_folder, RECIPIENT.mac_id).unwrap();
    fs::set_permissions(record, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        pending(data, CANDIDATE.mac_id, RECIPIENT.mac_id)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::PermissionDenied
    );
}

#[test]
fn issuer_skips_a_broken_enrollment_and_certifies_a_committed_peer() {
    let issuer = tempfile::tempdir().unwrap();
    let candidate = tempfile::tempdir().unwrap();
    let recipient = tempfile::tempdir().unwrap();
    let broken = BoardPeerIdentity {
        mac_id: "broken",
        environment_id: "broken-t3",
    };
    pair(issuer.path(), ISSUER, broken, 4);
    let broken_record = fs::read_dir(issuer.path().join("chat-host/board-pairs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(broken_record, "truncated enrollment").unwrap();

    pair(issuer.path(), ISSUER, CANDIDATE, 9);
    pair(issuer.path(), ISSUER, RECIPIENT, 7);
    pair(candidate.path(), CANDIDATE, ISSUER, 9);
    pair(recipient.path(), RECIPIENT, ISSUER, 7);

    let issuer_identity = identity(ISSUER);
    let candidate_identity = identity(CANDIDATE);
    let offer_to = |peer| super::issue(issuer.path(), &issuer_identity, &candidate_identity, peer);
    assert!(offer_to("missing-peer").is_none());
    assert!(offer_to(broken.mac_id).is_none());
    assert!(offer_to(CANDIDATE.mac_id).is_none());
    let issued = offer_to(RECIPIENT.mac_id).unwrap();
    remember(candidate.path(), ISSUER, CANDIDATE, &[issued]).unwrap();

    // The issuer's files are unavailable by the time the two peers connect.
    drop(issuer);
    let stored = pending(candidate.path(), CANDIDATE.mac_id, RECIPIENT.mac_id)
        .unwrap()
        .unwrap();
    EstablishedPair::verify_introduction(
        recipient.path(),
        ISSUER,
        RECIPIENT,
        CANDIDATE,
        &stored.recipient_tag,
    )
    .unwrap();
}
