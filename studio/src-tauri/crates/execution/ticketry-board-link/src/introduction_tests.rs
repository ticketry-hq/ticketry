use std::{io::ErrorKind, path::Path};

use crate::{BoardPeerIdentity, EstablishedPair};

const ISSUER: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "issuer",
    environment_id: "issuer-t3",
};
const RECIPIENT: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "recipient",
    environment_id: "recipient-t3",
};
const CANDIDATE: BoardPeerIdentity<'static> = BoardPeerIdentity {
    mac_id: "candidate",
    environment_id: "candidate-t3",
};

fn enroll(directory: &Path, local: BoardPeerIdentity<'_>, peer: BoardPeerIdentity<'_>, key: u8) {
    EstablishedPair::new(local.mac_id.into(), peer.mac_id.into(), [key; 32].into())
        .unwrap()
        .store(directory, peer.environment_id)
        .unwrap();
}

#[test]
fn recipient_verifies_a_private_introduction_after_the_issuer_goes_away() {
    let issuer_dir = tempfile::tempdir().unwrap();
    let recipient_dir = tempfile::tempdir().unwrap();
    enroll(issuer_dir.path(), ISSUER, RECIPIENT, 7);
    enroll(issuer_dir.path(), ISSUER, CANDIDATE, 9);
    enroll(recipient_dir.path(), RECIPIENT, ISSUER, 7);

    let token: [u8; 32] =
        EstablishedPair::issue_introduction(issuer_dir.path(), ISSUER, RECIPIENT, CANDIDATE)
            .unwrap();
    drop(issuer_dir);
    EstablishedPair::verify_introduction(
        recipient_dir.path(),
        ISSUER,
        RECIPIENT,
        CANDIDATE,
        &token,
    )
    .unwrap();
    assert!(EstablishedPair::peer_environment(
        recipient_dir.path(),
        RECIPIENT.mac_id,
        CANDIDATE.mac_id
    )
    .unwrap()
    .is_none());
}

#[test]
fn issuance_requires_both_pairs_with_their_exact_enrolled_environments() {
    let directory = tempfile::tempdir().unwrap();
    enroll(directory.path(), ISSUER, RECIPIENT, 7);
    let issue = |recipient, candidate| {
        EstablishedPair::issue_introduction(directory.path(), ISSUER, recipient, candidate)
    };
    assert_eq!(
        issue(RECIPIENT, CANDIDATE).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );

    enroll(directory.path(), ISSUER, CANDIDATE, 9);
    for (recipient, candidate) in [
        (
            BoardPeerIdentity {
                environment_id: "wrong-t3",
                ..RECIPIENT
            },
            CANDIDATE,
        ),
        (
            RECIPIENT,
            BoardPeerIdentity {
                environment_id: "wrong-t3",
                ..CANDIDATE
            },
        ),
    ] {
        assert_eq!(
            issue(recipient, candidate).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
    }
}

#[test]
fn the_tag_binds_the_roles_macs_environments_and_expected_candidate() {
    let issuer_dir = tempfile::tempdir().unwrap();
    let receiver_dir = tempfile::tempdir().unwrap();
    enroll(issuer_dir.path(), ISSUER, RECIPIENT, 7);
    enroll(issuer_dir.path(), ISSUER, CANDIDATE, 9);
    enroll(receiver_dir.path(), RECIPIENT, ISSUER, 7);
    let another_issuer = BoardPeerIdentity {
        mac_id: "other-issuer",
        environment_id: "other-issuer-t3",
    };
    let another_recipient = BoardPeerIdentity {
        mac_id: "other-recipient",
        environment_id: "other-recipient-t3",
    };
    // Even if fixtures deliberately reuse secret bytes, a tag cannot move
    // between roles, pairs, their environment scopes or the expected candidate.
    enroll(receiver_dir.path(), RECIPIENT, another_issuer, 7);
    enroll(receiver_dir.path(), another_recipient, ISSUER, 7);
    enroll(receiver_dir.path(), ISSUER, RECIPIENT, 7);
    let token =
        EstablishedPair::issue_introduction(issuer_dir.path(), ISSUER, RECIPIENT, CANDIDATE)
            .unwrap();
    for (issuer, recipient, candidate) in [
        (another_issuer, RECIPIENT, CANDIDATE),
        (ISSUER, another_recipient, CANDIDATE),
        (RECIPIENT, ISSUER, CANDIDATE),
        (
            BoardPeerIdentity {
                environment_id: "wrong-t3",
                ..ISSUER
            },
            RECIPIENT,
            CANDIDATE,
        ),
        (
            ISSUER,
            BoardPeerIdentity {
                environment_id: "wrong-t3",
                ..RECIPIENT
            },
            CANDIDATE,
        ),
        (
            ISSUER,
            RECIPIENT,
            BoardPeerIdentity {
                mac_id: "other-candidate",
                ..CANDIDATE
            },
        ),
        (
            ISSUER,
            RECIPIENT,
            BoardPeerIdentity {
                environment_id: "wrong-t3",
                ..CANDIDATE
            },
        ),
    ] {
        assert_eq!(
            EstablishedPair::verify_introduction(
                receiver_dir.path(),
                issuer,
                recipient,
                candidate,
                &token
            )
            .unwrap_err()
            .kind(),
            ErrorKind::PermissionDenied,
        );
    }
    let mut changed = token;
    changed[0] ^= 1;
    assert_eq!(
        EstablishedPair::verify_introduction(
            receiver_dir.path(),
            ISSUER,
            RECIPIENT,
            CANDIDATE,
            &changed
        )
        .unwrap_err()
        .kind(),
        ErrorKind::PermissionDenied,
    );
}

#[test]
fn invalid_identifiers_and_duplicate_roles_are_rejected_before_loading_a_pair() {
    let directory = tempfile::tempdir().unwrap();
    let long_id = "a".repeat(129);
    for identity in [
        ISSUER,
        RECIPIENT,
        BoardPeerIdentity {
            environment_id: ISSUER.environment_id,
            ..CANDIDATE
        },
        BoardPeerIdentity {
            mac_id: &long_id,
            ..CANDIDATE
        },
        BoardPeerIdentity {
            environment_id: "bad route",
            ..CANDIDATE
        },
    ] {
        assert_eq!(
            EstablishedPair::issue_introduction(directory.path(), ISSUER, RECIPIENT, identity)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidInput,
        );
    }
}
