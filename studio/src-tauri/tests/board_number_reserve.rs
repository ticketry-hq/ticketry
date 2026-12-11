//! CDN-3675: WorkItem numbers assigned by real public create and lookup.
#[path = "common/board_backend/mod.rs"]
mod board_backend;

use std::collections::HashSet;

use board_backend::{BoardBackend, BoardLink};
use sea_orm::ConnectionTrait;
use serde_json::{json, Value};
use ticketry_work_management::{
    accept_number_grant, claim_initial_number_reserves, grant_join_numbers, grant_number_refill,
    grant_number_remainder, number_refill_needed,
};

async fn create_ticket(board: &BoardBackend, project: &str, kind: &str, name: &str) -> Value {
    board
        .graphql(
            "mutation($project:String!,$kind:String!,$name:String!){
           create_work_item(project_id:$project,issue_type_id:$kind,name:$name){id sequenceId}
         }",
            json!({"project":project,"kind":kind,"name":name}),
        )
        .await
}

async fn create(board: &BoardBackend, project: &str, kind: &str, name: &str) -> Value {
    let response = create_ticket(board, project, kind, name).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"]["create_work_item"].clone()
}

async fn find_number(board: &BoardBackend, number: &Value) -> Value {
    let response = board
        .graphql(
            "query($number:String!){ worktrackerIssue(filters:{sequenceId:{eq:$number}}){nodes{id sequenceId}} }",
            json!({"number":number}),
        )
        .await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"]["worktrackerIssue"]["nodes"].clone()
}

async fn project_counter(board: &BoardBackend, project: &str) -> Value {
    let response = board
        .graphql(
            "query($p:String!){worktrackerProject(filters:{id:{eq:$p}}){nodes{seqCounter}}}",
            json!({"p":project}),
        )
        .await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"]["worktrackerProject"]["nodes"][0]["seqCounter"].clone()
}

async fn project_and_module_type(board: &BoardBackend) -> (String, String) {
    let catalogue = board
        .graphql(
            "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id level}}}",
            json!({}),
        )
        .await;
    assert!(catalogue["errors"].is_null(), "{catalogue}");
    let project = catalogue["data"]["worktrackerProject"]["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = catalogue["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|kind| kind["level"] == "module")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (project, kind)
}

#[tokio::test]
async fn partitions_create_immediately_then_converge_and_return_to_ordinary_numbers() {
    let left = BoardBackend::start(2_000).await;
    let (project, kind) = project_and_module_type(&left).await;
    let (project, kind) = (project.as_str(), kind.as_str());
    let database_project = project.replace('-', "");
    let original = create(&left, project, kind, "Before sharing").await;
    assert_eq!(original["sequenceId"], "1");

    let right = BoardBackend::joined_from(&left, 1_000).await;
    let refused = ticketry_board_sync::install(right.database(), right.mac_id())
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("requires number authority"),
        "{refused}"
    );
    claim_initial_number_reserves(left.database(), left.mac_id())
        .await
        .unwrap();
    let join = grant_join_numbers(left.database(), "join", right.mac_id())
        .await
        .unwrap();
    assert_eq!(
        grant_join_numbers(left.database(), "join", right.mac_id())
            .await
            .unwrap(),
        join
    );
    accept_number_grant(right.database(), right.mac_id(), left.mac_id(), &join)
        .await
        .unwrap();
    accept_number_grant(right.database(), right.mac_id(), left.mac_id(), &join)
        .await
        .unwrap();
    for board in [&left, &right] {
        ticketry_board_sync::install(board.database(), board.mac_id())
            .await
            .unwrap();
    }

    let mut link = BoardLink::new();
    let (left_socket, right_socket) = link.restore();
    link.cut().await;
    drop((left_socket, right_socket));

    let left_first = create(&left, project, kind, "Left while apart").await;
    assert_eq!(left_first["sequenceId"], "202");
    assert!(!number_refill_needed(right.database(), &database_project)
        .await
        .unwrap());
    let mut issued = HashSet::from(["1".to_owned(), "202".to_owned()]);
    for n in 2..=201 {
        let ticket = create(&right, project, kind, &format!("Right offline {n}")).await;
        assert_eq!(ticket["sequenceId"], n.to_string());
        assert!(issued.insert(n.to_string()));
        if n == 101 {
            assert!(number_refill_needed(right.database(), &database_project)
                .await
                .unwrap());
        }
    }
    let overflow = create(&right, project, kind, "Right overflow").await;
    assert_eq!(overflow["sequenceId"], "100001");
    assert_eq!(project_counter(&right, project).await, 201);

    // Seed the next issuance over the integer wire range without creating
    // billions of rows. The actual allocation, persistence and read are public.
    right
        .database()
        .execute_unprepared(
            "UPDATE board_number_overflow_cursors SET next_number='9223372036854775808000000'",
        )
        .await
        .unwrap();
    let giant = create(&right, project, kind, "Beyond i64").await;
    assert_eq!(giant["sequenceId"], "9223372036854775808000001");
    assert_eq!(project_counter(&right, project).await, 201);
    assert_eq!(
        find_number(&right, &giant["sequenceId"]).await,
        json!([giant])
    );

    let refill = grant_number_refill(left.database(), "refill", &database_project, right.mac_id())
        .await
        .unwrap();
    assert_eq!(
        grant_number_refill(left.database(), "refill", &database_project, right.mac_id())
            .await
            .unwrap(),
        refill
    );
    accept_number_grant(right.database(), right.mac_id(), left.mac_id(), &refill)
        .await
        .unwrap();
    let ordinary = create(&right, project, kind, "Right back in its reserve").await;
    assert_eq!(ordinary["sequenceId"], "402");

    let transfer = grant_number_remainder(
        left.database(),
        "remainder",
        &database_project,
        right.mac_id(),
    )
    .await
    .unwrap();
    accept_number_grant(right.database(), right.mac_id(), left.mac_id(), &transfer)
        .await
        .unwrap();

    let (mut a, mut b) = link.restore();
    let a_events = left.events();
    let b_events = right.events();
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        // Replicate bounded batches the same way a connected link does.
        for _ in 0..8 {
            tokio::try_join!(
                ticketry_board_sync::synchronize(
                    left.database(),
                    &a_events,
                    right.mac_id(),
                    &mut a
                ),
                ticketry_board_sync::synchronize(
                    right.database(),
                    &b_events,
                    left.mac_id(),
                    &mut b
                ),
            )
            .unwrap();
            // Ordinary was created after giant, so this proves the backlog
            // reached both numbers before testing their ordering.
            if find_number(&left, &ordinary["sequenceId"]).await == json!([ordinary]) {
                return;
            }
        }
        panic!("the latest right-board ticket did not arrive after eight sync exchanges");
    })
    .await
    .unwrap();
    link.cut().await;

    for board in [&left, &right] {
        // Received ordinary numbers update the project high-water mark.
        // Received overflow numbers leave that mark alone.
        assert_eq!(project_counter(board, project).await, 402);
        for ticket in [&original, &left_first, &overflow, &giant, &ordinary] {
            assert_eq!(
                find_number(board, &ticket["sequenceId"]).await,
                json!([ticket])
            );
        }
        let ordered = board.graphql(
            "{worktrackerIssue(orderBy:{sequenceId:DESC},pagination:{offset:{limit:3,offset:0}}){nodes{sequenceId}}}",
            json!({}),
        ).await;
        assert_eq!(
            ordered["data"]["worktrackerIssue"]["nodes"],
            json!([
                {"sequenceId":giant["sequenceId"]},
                {"sequenceId":overflow["sequenceId"]},
                {"sequenceId":ordinary["sequenceId"]},
            ])
        );
    }
    // Receiving a much higher number cannot skip the donor's next owned key.
    let next_left = create(&left, project, kind, "Left after catch-up").await;
    assert_eq!(next_left["sequenceId"], "203");

    // Simulate a damaged previously activated board. Creation must fail
    // rather than using seq_counter once capture is present.
    right
        .database()
        .execute_unprepared("DELETE FROM board_number_local")
        .await
        .unwrap();
    let refused = create_ticket(&right, project, kind, "Missing local authority").await;
    assert!(
        refused["errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty()),
        "{refused}"
    );
    assert!(refused["data"]["create_work_item"].is_null(), "{refused}");
}

#[tokio::test]
async fn separated_donors_split_their_bands_without_reissuing_numbers() {
    let left = BoardBackend::start(2_000).await;
    let (project, kind) = project_and_module_type(&left).await;
    // Start at the ordinary ceiling so the public creates exercise only the
    // overflow bands, including numbers already issued before a split.
    left.database()
        .execute_unprepared("UPDATE worktracker_project SET seq_counter = 99999")
        .await
        .unwrap();
    let right = BoardBackend::joined_from(&left, 1_000).await;
    let left_guest = BoardBackend::joined_from(&left, 3_000).await;
    let right_guest = BoardBackend::joined_from(&left, 4_000).await;
    left.install_sync(&[&right]).await;

    let mut issued = HashSet::new();
    for (donor, guest) in [(&left, &left_guest), (&right, &right_guest)] {
        let earlier = create(donor, &project, &kind, "Issued before the split").await;
        assert!(issued.insert(earlier["sequenceId"].clone()));
        donor.install_sync(&[guest]).await;
    }
    for board in [&left, &right, &left_guest, &right_guest] {
        for attempt in 0..4 {
            let item = create(
                board,
                &project,
                &kind,
                &format!("Issued after split {attempt}"),
            )
            .await;
            let number = &item["sequenceId"];
            assert!(number.as_str().unwrap().parse::<u64>().unwrap() >= 100_000);
            assert!(issued.insert(number.clone()), "{number} was already issued");
            assert_eq!(find_number(board, number).await, json!([item]));
        }
        assert_eq!(project_counter(board, &project).await, 99999);
    }
}

#[tokio::test]
async fn a_reachable_peer_refills_the_reserve_when_half_is_used() {
    use ticketry_settings::{assign_board_person, BoardPersonChoice};
    use ticketry_work_management::synchronize_board_with_number_refills;

    let left = BoardBackend::start(2_000).await;
    let (project, kind) = project_and_module_type(&left).await;
    let (project, kind) = (project.as_str(), kind.as_str());
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    for (board, name, person) in [(&left, "Office Mac", "Mina"), (&right, "Travel Mac", "Jo")] {
        assign_board_person(
            board.database(),
            name,
            BoardPersonChoice::new_person(person),
        )
        .await
        .unwrap();
    }
    for n in 1..=100 {
        let created = create(&right, project, kind, &format!("Reserve usage {n}")).await;
        assert_eq!(created["sequenceId"], n.to_string());
    }
    assert!(number_refill_needed(right.database(), project)
        .await
        .unwrap());
    // These projects have no available donor reserve and sort before the one
    // where a refill is possible. A declined round must advance past them.
    for index in 1..=16 {
        let id = format!("{index:032x}");
        assert!(id < project.replace('-', ""));
        let name = format!("Without spare numbers {index}");
        left.database()
            .execute_raw(sea_orm::Statement::from_sql_and_values(
                sea_orm::DbBackend::Sqlite,
                "INSERT INTO worktracker_project
                 (id, name, slug, description, seq_counter, state_revision, created_at,
                  updated_at, onboarding_required)
             SELECT ?, ?, ?, '', 0, 0, created_at, updated_at, 0
                FROM worktracker_project WHERE id = ?",
                [
                    id.as_str().into(),
                    name.into(),
                    format!("no-spare-numbers-{index}").into(),
                    project.replace('-', "").into(),
                ],
            ))
            .await
            .unwrap();
    }
    let mut link = BoardLink::new();
    let left_events = left.events();
    let right_events = right.events();
    for round in 0..2 {
        let (mut a, mut b) = link.restore();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::try_join!(
                synchronize_board_with_number_refills(
                    left.database(),
                    &left_events,
                    right.mac_id(),
                    &mut a,
                    None,
                ),
                synchronize_board_with_number_refills(
                    right.database(),
                    &right_events,
                    left.mac_id(),
                    &mut b,
                    None,
                ),
            )
        })
        .await
        .unwrap()
        .unwrap();
        link.cut().await;
        if round == 0 {
            assert!(number_refill_needed(right.database(), project)
                .await
                .unwrap());
        }
    }
    assert!(!number_refill_needed(right.database(), project)
        .await
        .unwrap());
    for n in 101..=201 {
        let created = create(&right, project, kind, &format!("Refilled usage {n}")).await;
        assert_eq!(created["sequenceId"], n.to_string());
    }
    let still_owned = create(&left, project, kind, "Donor onward").await;
    assert_eq!(still_owned["sequenceId"], "401");
}
