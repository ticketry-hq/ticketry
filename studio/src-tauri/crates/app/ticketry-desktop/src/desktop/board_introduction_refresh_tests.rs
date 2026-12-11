use super::*;
use ticketry_board_link::EstablishedPair;

#[test]
fn refresh_requests_admit_only_bounded_distinct_mac_ids() {
    assert!(valid_page(&["mac_A".into(), "mac-B".into()]));
    assert!(!valid_page(&[]));
    assert!(!valid_page(&["mac".into(), "mac".into()]));
    assert!(!valid_page(&["../mac".into()]));
    assert!(!valid_page(&["a".repeat(129)]));
    let oversized: Vec<_> = (0..=PAGE_SIZE).map(|n| format!("mac-{n}")).collect();
    assert!(!valid_page(&oversized));
}

#[tokio::test]
async fn back_to_back_joins_can_refresh_after_the_other_member_commits() {
    use sea_orm::{ConnectionTrait, Database, TransactionTrait};

    let database = Database::connect("sqlite::memory:").await.unwrap();
    ticketry_settings::install_board_people_schema(&database)
        .await
        .unwrap();
    database
        .execute_unprepared(
            "INSERT INTO board_people VALUES ('person', 'Person');
         INSERT INTO board_macs VALUES
            ('sponsor', 'Sponsor', 'person'), ('fourth', 'Fourth', 'person');",
        )
        .await
        .unwrap();
    let transaction = database.begin().await.unwrap();
    ticketry_settings::initialize_board_mac_identity(&transaction, "sponsor")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    ticketry_settings::install_board_membership_schema(&database)
        .await
        .unwrap();

    let directory = tempfile::tempdir().unwrap();
    for (mac, environment, key) in [("third", "third-t3", 3), ("fourth", "fourth-t3", 4)] {
        EstablishedPair::new("sponsor".into(), mac.into(), [key; 32].into())
            .unwrap()
            .store(directory.path(), environment)
            .unwrap();
    }
    let refresh = || {
        offer(
            &database,
            directory.path(),
            "sponsor",
            "sponsor-t3",
            "fourth",
            IntroductionRequest {
                missing: vec!["third".into()],
            },
        )
    };
    assert!(refresh().await.unwrap().is_empty());

    // The third Mac had authenticated while the fourth fetched its join
    // snapshot. Their direct pair becomes eligible only after replication
    // delivers the third Mac's committed member row to the sponsor.
    database
        .execute_unprepared("INSERT INTO board_macs VALUES ('third', 'Third', 'person')")
        .await
        .unwrap();
    let offers = refresh().await.unwrap();
    let [offer] = offers.as_slice() else {
        panic!("refresh should introduce the newly committed third Mac");
    };
    assert_eq!(&offer.candidate.mac_id, "fourth");
    assert_eq!(&offer.recipient.mac_id, "third");
    assert_eq!(&offer.recipient.environment_id, "third-t3");
    assert_ne!(offer.candidate_tag, offer.recipient_tag);

    database
        .execute_unprepared(
            "INSERT INTO board_mac_departures VALUES ('leave-third', 'third', 'third', 'leave')",
        )
        .await
        .unwrap();
    assert!(refresh().await.unwrap().is_empty());

    let departed_candidate = super::offer(
        &database,
        directory.path(),
        "sponsor",
        "sponsor-t3",
        "third",
        IntroductionRequest {
            missing: vec!["fourth".into()],
        },
    )
    .await;
    assert_eq!(
        departed_candidate.err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
}

#[tokio::test]
async fn refresh_replaces_departed_sponsor_on_both_peers_despite_an_unreadable_record() {
    use sea_orm::{ConnectionTrait, Database, TransactionTrait};

    fn identity(id: &str) -> IntroductionIdentity {
        IntroductionIdentity {
            mac_id: id.into(),
            environment_id: format!("{id}-t3"),
        }
    }

    fn make_pair(
        directory: &Path,
        local: &IntroductionIdentity,
        peer: &IntroductionIdentity,
        key: u8,
    ) {
        EstablishedPair::new(local.mac_id.clone(), peer.mac_id.clone(), [key; 32].into())
            .unwrap()
            .store(directory, &peer.environment_id)
            .unwrap();
    }

    let departed = identity("departed");
    let sponsor = identity("sponsor");
    let third = identity("third");
    let fourth = identity("fourth");
    let broken_peer = identity("broken");
    let departed_dir = tempfile::tempdir().unwrap();
    let sponsor_dir = tempfile::tempdir().unwrap();
    make_pair(sponsor_dir.path(), &sponsor, &broken_peer, 7);
    for (candidate, key) in [(&third, 3), (&fourth, 4)] {
        make_pair(departed_dir.path(), &departed, candidate, key);
        make_pair(sponsor_dir.path(), &sponsor, candidate, key + 10);
    }

    for (local, peer, key) in [(&third, &fourth, 3), (&fourth, &third, 4)] {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::connect("sqlite::memory:").await.unwrap();
        ticketry_settings::install_board_people_schema(&database)
            .await
            .unwrap();
        ticketry_settings::install_board_membership_schema(&database)
            .await
            .unwrap();
        database
            .execute_unprepared(
                "INSERT INTO board_people VALUES ('person', 'Person');
             INSERT INTO board_macs VALUES
                ('departed', 'Departed', 'person'), ('sponsor', 'Sponsor', 'person'),
                ('third', 'Third', 'person'), ('fourth', 'Fourth', 'person'),
                ('broken', 'Broken', 'person');",
            )
            .await
            .unwrap();
        let tx = database.begin().await.unwrap();
        ticketry_settings::initialize_board_mac_identity(&tx, &local.mac_id)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        make_pair(directory.path(), local, &departed, key);
        make_pair(directory.path(), local, &sponsor, key + 10);
        let old = board_introductions::issue(departed_dir.path(), &departed, local, &peer.mac_id)
            .unwrap();
        board_introductions::remember(
            directory.path(),
            departed.as_peer(),
            local.as_peer(),
            &[old],
        )
        .unwrap();
        let good = || {
            board_introductions::issue(sponsor_dir.path(), &sponsor, local, &peer.mac_id).unwrap()
        };
        let missing = [broken_peer.mac_id.clone(), peer.mac_id.clone()];
        let saved_issuer = || {
            board_introductions::pending(directory.path(), &local.mac_id, &peer.mac_id)
                .unwrap()
                .unwrap()
                .issuer
                .mac_id
        };
        save_response(
            &database,
            directory.path(),
            &sponsor,
            local,
            &missing,
            &[good()],
        )
        .await
        .unwrap();
        assert_eq!(saved_issuer(), departed.mac_id);

        database
            .execute_unprepared(
                "INSERT INTO board_mac_departures VALUES ('left', 'departed', 'departed', 'leave')",
            )
            .await
            .unwrap();
        let mut forged = good();
        forged.candidate_tag[0] ^= 1;
        assert!(save_response(
            &database,
            directory.path(),
            &sponsor,
            local,
            &missing,
            &[forged]
        )
        .await
        .is_err());
        assert_eq!(saved_issuer(), departed.mac_id);

        let broken =
            board_introductions::issue(sponsor_dir.path(), &sponsor, local, &broken_peer.mac_id)
                .unwrap();
        let broken_path = directory
            .path()
            .join("chat-host/board-introductions")
            .join(&local.mac_id)
            .join("broken.json");
        std::fs::write(&broken_path, b"unreadable introduction").unwrap();
        assert!(save_response(
            &database,
            directory.path(),
            &sponsor,
            local,
            &missing,
            &[broken, good()]
        )
        .await
        .is_err());
        assert_eq!(saved_issuer(), sponsor.mac_id);
        assert_eq!(
            std::fs::read(&broken_path).unwrap(),
            b"unreadable introduction"
        );

        make_pair(directory.path(), local, peer, 23);
        board_introductions::completed(directory.path(), &local.mac_id, &peer.mac_id).unwrap();
        save_response(
            &database,
            directory.path(),
            &sponsor,
            local,
            &missing,
            &[good()],
        )
        .await
        .unwrap();
        assert!(
            board_introductions::pending(directory.path(), &local.mac_id, &peer.mac_id)
                .unwrap()
                .is_none()
        );
    }
}
