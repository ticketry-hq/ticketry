use super::*;
use sea_orm::{ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, Statement};
use ticketry_agent_execution::{
    apply_local_board_workflow_request, receive_board_workflow_request, BoardWorkflowAction,
    BoardWorkflowOutcome, BoardWorkflowRequest,
};
use ticketry_board_sync::work_item_state_stamp;
use ticketry_entities::{
    agent_run, automation_attempt, issue, issue_type, issue_type_transition, launch_binding,
    state as state_row,
};
use ticketry_launch::{ChatHostSlot, Delivery, RunStanding};
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};
use ticketry_work_management::{
    transition_with_board_workflow, TransitionOrigin, TransitionWorkItem,
};

#[path = "remote_workflow/auto_start.rs"]
mod auto_start;

#[allow(dead_code)]
#[path = "../../../crates/execution/ticketry-agent-execution/tests/it/chat_host_fake.rs"]
mod chat_host_fake;

#[tokio::test]
async fn owner_ends_the_exact_workflow_chat_without_launch_consent() {
    check_owned_workflow(BoardWorkflowAction::End, AuthorMove::Absent).await;
}

#[tokio::test]
async fn owner_continues_the_exact_workflow_chat_and_recovers_a_lost_answer() {
    check_owned_workflow(BoardWorkflowAction::Continue, AuthorMove::Absent).await;
}

#[tokio::test]
async fn replacement_keeps_confirmed_ends_when_another_owner_is_unreachable() {
    check_owned_workflow(BoardWorkflowAction::End, AuthorMove::Retry).await;
}

#[tokio::test]
async fn replacement_preserves_end_receipts_when_the_move_becomes_stale() {
    check_owned_workflow(BoardWorkflowAction::End, AuthorMove::Stale).await;
}

#[tokio::test]
async fn mixed_owner_handoff_prefers_the_authoring_mac() {
    check_owned_workflow(BoardWorkflowAction::Continue, AuthorMove::PickLocal).await;
}

#[tokio::test]
async fn only_a_definitively_ended_handoff_pin_can_be_reselected() {
    check_owned_workflow(BoardWorkflowAction::Continue, AuthorMove::Repin).await;
}

#[tokio::test]
async fn mcp_commits_an_allowed_move_through_the_shared_board_workflow_sender() {
    let board = MoveBoard::start().await;
    let author = ticketry_settings::assign_board_person(
        board.left.database(),
        "Author Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    ticketry_settings::assign_board_person(
        board.right.database(),
        "Owner Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    field(
        &board.left,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:true,handoff:false,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.waiting,"b":board.review,"r":revision(&board.left, &board.kind).await}),
        "create_issue_type_transition",
    ).await;
    board.move_on(&board.left, &board.waiting).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;

    let run = "b7aac94dc05344b88d14e77798ff75fe";
    let ticket = board.id.as_str().unwrap();
    let ticket_id = ticket.replace('-', "");
    prepare_workflow_run(&board, &board.right, &ticket_id, run, "automation").await;
    sync(&board.left, &board.right, &mut link).await;
    let (host_slot, host) = chat_host_fake::ready_slot();
    host.set_standing(run, RunStanding::Live);

    let mcp = board.left.start_mcp_with_board_workflow().await;
    let owner_database = board.right.database().clone();
    let owner_mac = board.right.mac_id().to_owned();
    board
        .left
        .board_workflow_slot()
        .install(move |owner, request| {
            assert_eq!(owner, owner_mac);
            assert_eq!(request.person_id, author.person_id);
            assert_eq!(request.issue_id, ticket_id);
            assert_eq!(request.run_id, run);
            assert_eq!(request.action, BoardWorkflowAction::End);
            let owner_database = owner_database.clone();
            let host_slot = host_slot.clone();
            let author_mac = author.mac_id.clone();
            async move {
                receive_board_workflow_request(&owner_database, &host_slot, &author_mac, request)
                    .await
            }
        });
    let mut client = ticketry_mcp::SocketClient::connect_global(mcp.socket_path()).await;
    let result = client
        .structured(
            1,
            "update_task_status",
            json!({"project_id":board.project,"task_id":ticket,"status_name":"Board move review"}),
        )
        .await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(board.current_state(&board.left).await, board.review);
    assert_eq!(*host.ends.lock().unwrap(), [run]);
    assert!(agent_run::Entity::find_by_id(run)
        .one(board.right.database())
        .await
        .unwrap()
        .unwrap()
        .ended_at
        .is_some());
    assert_eq!(board.current_state(&board.right).await, board.waiting);
    mcp.shutdown().await;
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum AuthorMove {
    Absent,
    Retry,
    Stale,
    PickLocal,
    Repin,
}

async fn check_owned_workflow(action: BoardWorkflowAction, author_move: AuthorMove) {
    let board = MoveBoard::start().await;
    let source = ticketry_settings::assign_board_person(
        board.left.database(),
        "Office Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    let owner = ticketry_settings::assign_board_person(
        board.right.database(),
        "Travel Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    let handoff = action == BoardWorkflowAction::Continue;
    field(
        &board.left,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!,$handoff:Boolean!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:$handoff,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.waiting,"b":board.review,"r":revision(&board.left, &board.kind).await,"handoff":handoff}),
        "create_issue_type_transition",
    ).await;
    let competing_destination = if handoff && author_move == AuthorMove::Absent {
        let destination = state(&board.left, &board.project, "Competing review", "started").await;
        field(
            &board.left,
            "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:true,workflow_revision:$r){id}}",
            json!({"t":board.kind,"a":board.waiting,"b":destination,"r":revision(&board.left, &board.kind).await}),
            "create_issue_type_transition",
        ).await;
        field(
            &board.left,
            r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Try an alternative.",auto_start:true){autoStart}}"#,
            json!({"t":board.kind,"s":destination,"r":revision(&board.left, &board.kind).await}),
            "upsert_issue_type_launch_binding",
        ).await;
        Some(destination.as_str().unwrap().replace('-', ""))
    } else {
        None
    };
    let ticket_id = board.id.as_str().unwrap().replace('-', "");
    assert_eq!(
        work_item_state_stamp(board.left.database(), &ticket_id)
            .await
            .unwrap(),
        None
    );

    // The sender observes an authored state that was captured and applied.
    // The derived revisions differ when the receiver applies other board
    // writes before this WorkItem update.
    board.move_on(&board.left, &board.waiting).await;
    let database = board.right.database();
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_project SET state_revision = state_revision + 100 WHERE id = ?",
            [board.project.replace('-', "").into()],
        ))
        .await
        .unwrap();
    // This fixture copies the initial database. Give the owner its own
    // stale-write counter, as a snapshot install would, with identical policy.
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_issuetype SET workflow_revision = 1 WHERE id = ?",
            [board.kind.as_str().unwrap().replace('-', "").into()],
        ))
        .await
        .unwrap();
    sync(&board.left, &board.right, &mut BoardLink::new()).await;
    let sender_ticket = issue::Entity::find_by_id(&ticket_id)
        .one(board.left.database())
        .await
        .unwrap()
        .unwrap();
    let receiver_ticket = issue::Entity::find_by_id(&ticket_id)
        .one(database)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(
        revision(&board.left, &board.kind).await,
        revision(&board.right, &board.kind).await,
    );
    assert_ne!(sender_ticket.state_revision, receiver_ticket.state_revision);
    let sender_stamp = work_item_state_stamp(board.left.database(), &ticket_id)
        .await
        .unwrap();
    assert!(sender_stamp.is_some());
    assert_eq!(
        sender_stamp,
        work_item_state_stamp(database, &ticket_id).await.unwrap()
    );
    let first = "19810656a5364ec6b10675c6dfa94142";
    let second = "b6cffe2222ac4363aa7b2219a621a956";
    let fallback = "8db2a90b91bb4436a596e5893ec3ee49";
    if author_move == AuthorMove::Repin {
        prepare_workflow_run(&board, &board.right, &ticket_id, fallback, "automation").await;
    }
    let first_kind = if author_move == AuthorMove::Repin {
        "automation"
    } else {
        "task"
    };
    prepare_workflow_run(&board, &board.right, &ticket_id, first, first_kind).await;
    prepare_workflow_run(&board, &board.right, &ticket_id, second, "task").await;
    let (slot, host) = chat_host_fake::ready_slot();
    host.set_standing(first, RunStanding::Live);
    let request = BoardWorkflowRequest {
        person_id: source.person_id,
        issue_id: ticket_id,
        run_id: first.into(),
        from_state_id: sender_ticket.state_id.unwrap(),
        destination_state_id: board.review.as_str().unwrap().replace('-', ""),
        source_state_stamp: sender_stamp,
        workflow_revision: revision(&board.left, &board.kind).await.as_i64().unwrap() as i32,
        policy_observation: observe_policy(&board, board.review.as_str().unwrap()).await,
        action,
    };
    let receive =
        |request| receive_board_workflow_request(database, &slot, board.left.mac_id(), request);
    assert_eq!(
        receive(BoardWorkflowRequest {
            person_id: owner.person_id,
            ..request.clone()
        })
        .await,
        Err("workflow_person_mismatch"),
    );
    assert_eq!(
        receive(BoardWorkflowRequest {
            run_id: second.into(),
            ..request.clone()
        })
        .await,
        Err("workflow_chat_not_owned"),
    );
    assert_eq!(
        receive(BoardWorkflowRequest {
            source_state_stamp: None,
            ..request.clone()
        })
        .await,
        Err("workflow_state_changed"),
    );
    match action {
        BoardWorkflowAction::End if author_move != AuthorMove::Absent => {
            let local_id = "8db2a90b91bb4436a596e5893ec3ee49";
            prepare_workflow_run(&board, &board.left, &request.issue_id, local_id, "task").await;
            let author = board.left.database();
            author
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE agent_runs SET started_at = '2020-01-01T00:00:00Z' WHERE id = ?",
                    [local_id.into()],
                ))
                .await
                .unwrap();
            sync(&board.right, &board.left, &mut BoardLink::new()).await;
            let (local_slot, local_host) = chat_host_fake::ready_slot();
            local_host.set_standing(local_id, RunStanding::Live);
            let input = TransitionWorkItem {
                id: request.issue_id.clone(),
                target_state_id: request.destination_state_id.clone(),
                origin: TransitionOrigin::Human,
            };
            let source_mac = board.left.mac_id();
            let owner_mac = board.right.mac_id();
            let local_slot = &local_slot;
            let pinned_issue_id = request.issue_id.as_str();
            let send = |round: u8| {
                move |owner: String, pinned: BoardWorkflowRequest| async move {
                    assert_eq!(pinned.action, BoardWorkflowAction::End);
                    if owner == owner_mac {
                        assert_ne!(round, 2, "a confirmed remote End is never sent twice");
                        assert_eq!(pinned.run_id, first);
                        if round == 0 {
                            return Err("workflow_peer_unavailable");
                        }
                        return receive(pinned).await;
                    }
                    assert_eq!(owner, source_mac);
                    assert_ne!(
                        round, 0,
                        "the remote owner must be contacted before the local End"
                    );
                    assert_eq!(pinned.run_id, local_id);
                    if round == 1 {
                        return Err("chat_host_unavailable");
                    }
                    let result =
                        apply_local_board_workflow_request(author, local_slot, source_mac, pinned)
                            .await;
                    if author_move == AuthorMove::Stale {
                        author.execute_raw(Statement::from_sql_and_values(
                            DbBackend::Sqlite,
                            "UPDATE worktracker_issue SET state_revision = state_revision + 1 WHERE id = ?",
                            [pinned_issue_id.into()],
                        )).await.unwrap();
                    }
                    result
                }
            };
            let error = transition_with_board_workflow(author, input.clone(), None, None, send(0))
                .await
                .unwrap_err();
            assert!(error.to_string().contains("Travel Mac"));
            assert!(local_host.ends.lock().unwrap().is_empty());
            assert!(host.ends.lock().unwrap().is_empty());
            let error = transition_with_board_workflow(author, input.clone(), None, None, send(1))
                .await
                .unwrap_err();
            assert!(error.to_string().contains("Office Mac"));
            assert!(error.to_string().contains("One Workflow chat ended"));
            assert_eq!(board.current_state(&board.left).await, board.waiting);
            assert!(local_host.ends.lock().unwrap().is_empty());
            assert_eq!(*host.ends.lock().unwrap(), [first.to_owned()]);
            let moved = transition_with_board_workflow(author, input, None, None, send(2)).await;
            if author_move == AuthorMove::Stale {
                let error = moved.unwrap_err();
                assert_eq!(error.code(), "remote_workflow_action_move_refused");
                assert!(error.to_string().contains("Workflow chats ended"));
                assert_eq!(board.current_state(&board.left).await, board.waiting);
                let receipt_count: i64 = author
                    .query_one_raw(Statement::from_string(
                        DbBackend::Sqlite,
                        "SELECT count(*) AS count FROM board_workflow_end_receipts",
                    ))
                    .await
                    .unwrap()
                    .unwrap()
                    .try_get("", "count")
                    .unwrap();
                assert_eq!(receipt_count, 2);
            } else {
                moved.unwrap();
                assert_eq!(board.current_state(&board.left).await, board.review);
            }
            assert_eq!(*host.ends.lock().unwrap(), [first.to_owned()]);
            assert_eq!(
                ticketry_runs::remote_workflow_mac(author, &request.issue_id)
                    .await
                    .unwrap(),
                None
            );
            assert_eq!(*local_host.ends.lock().unwrap(), [local_id.to_owned()]);
            assert!(automation_attempt::Entity::find()
                .filter(automation_attempt::Column::IssueId.eq(&request.issue_id))
                .one(author)
                .await
                .unwrap()
                .is_none());
        }
        BoardWorkflowAction::End => {
            for _ in 0..2 {
                assert_eq!(
                    receive(request.clone()).await,
                    Ok(BoardWorkflowOutcome::Ended)
                );
            }
            assert_eq!(*host.ends.lock().unwrap(), [first.to_owned()]);
            assert!(host.deliveries.lock().unwrap().is_empty());
            let offline = ChatHostSlot::new();
            let replay = || {
                receive_board_workflow_request(
                    database,
                    &offline,
                    board.left.mac_id(),
                    request.clone(),
                )
            };
            assert_eq!(replay().await, Err("previous_run_unconfirmed"));
            database
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE t3_cleanup_journal SET state = 'confirmed' WHERE agent_run_id = ?",
                    [first.into()],
                ))
                .await
                .unwrap();
            assert_eq!(replay().await, Ok(BoardWorkflowOutcome::Ended));
        }
        BoardWorkflowAction::Continue if author_move == AuthorMove::Repin => {
            host.set_standing(fallback, RunStanding::Live);
            host.answer([Ok(Delivery::Sent)]);
            sync(&board.right, &board.left, &mut BoardLink::new()).await;
            let author = board.left.database();
            let input = TransitionWorkItem {
                id: request.issue_id.clone(),
                target_state_id: request.destination_state_id.clone(),
                origin: TransitionOrigin::Human,
            };
            let owner_mac = board.right.mac_id();
            let failed = |code: &'static str| {
                move |owner: String, pinned: BoardWorkflowRequest| async move {
                    assert_eq!(owner, owner_mac);
                    assert_eq!(pinned.run_id, first);
                    Err(code)
                }
            };
            for code in ["workflow_peer_unavailable", "workflow_chat_ended"] {
                let error =
                    transition_with_board_workflow(author, input.clone(), None, None, failed(code))
                        .await
                        .unwrap_err();
                assert_eq!(error.code(), code);
                assert_eq!(board.current_state(&board.left).await, board.waiting);
            }
            // Move the last observation out of consideration after the
            // definitive refusal. The guarded source state is unchanged.
            database
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE agent_runs SET ended_at = '2026-12-10T09:30:00Z' WHERE id = ?",
                    [first.into()],
                ))
                .await
                .unwrap();
            sync(&board.right, &board.left, &mut BoardLink::new()).await;
            let send = |owner: String, pinned: BoardWorkflowRequest| async move {
                assert_eq!(owner, owner_mac);
                assert_eq!(pinned.run_id, fallback);
                receive(pinned).await
            };
            transition_with_board_workflow(author, input, None, None, send)
                .await
                .unwrap();
            assert_eq!(board.current_state(&board.left).await, board.review);
            assert_eq!(host.deliveries.lock().unwrap().len(), 1);
        }
        BoardWorkflowAction::Continue if author_move == AuthorMove::PickLocal => {
            let local_id = "8db2a90b91bb4436a596e5893ec3ee49";
            prepare_workflow_run(&board, &board.left, &request.issue_id, local_id, "task").await;
            let author = board.left.database();
            author
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE agent_runs SET started_at = '2030-01-01T00:00:00Z' WHERE id = ?",
                    [local_id.into()],
                ))
                .await
                .unwrap();
            sync(&board.right, &board.left, &mut BoardLink::new()).await;
            let (local_slot, local_host) = chat_host_fake::ready_slot();
            local_host.set_standing(local_id, RunStanding::Live);
            local_host.answer([Ok(Delivery::Sent)]);
            let source_mac = board.left.mac_id();
            let local_slot = &local_slot;
            let input = TransitionWorkItem {
                id: request.issue_id.clone(),
                target_state_id: request.destination_state_id.clone(),
                origin: TransitionOrigin::Human,
            };
            let send = |owner: String, pinned: BoardWorkflowRequest| async move {
                assert_eq!(owner, source_mac);
                assert_eq!(pinned.run_id, local_id);
                apply_local_board_workflow_request(author, local_slot, source_mac, pinned).await
            };
            transition_with_board_workflow(author, input, None, None, send)
                .await
                .unwrap();
            assert_eq!(board.current_state(&board.left).await, board.review);
            assert_eq!(local_host.deliveries.lock().unwrap().len(), 1);
            assert!(local_host.ends.lock().unwrap().is_empty());
            assert!(host.deliveries.lock().unwrap().is_empty());
            assert!(host.ends.lock().unwrap().is_empty());
        }
        BoardWorkflowAction::Continue => {
            field(
                &board.right,
                r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Unseen policy edit"){prompt}}"#,
                json!({"t":board.kind,"s":board.review,"r":revision(&board.right, &board.kind).await}),
                "upsert_issue_type_launch_binding",
            ).await;
            assert_eq!(
                receive(request.clone()).await,
                Err("workflow_state_changed")
            );
            assert!(host.deliveries.lock().unwrap().is_empty());
            field(
                &board.right,
                r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Review this ticket."){prompt}}"#,
                json!({"t":board.kind,"s":board.review,"r":revision(&board.right, &board.kind).await}),
                "upsert_issue_type_launch_binding",
            ).await;
            host.answer([Ok(Delivery::InFlight)]);
            assert_eq!(
                receive(request.clone()).await,
                Ok(BoardWorkflowOutcome::InFlight)
            );
            let competing_destination = competing_destination.unwrap();
            assert_eq!(
                receive(BoardWorkflowRequest {
                    policy_observation: observe_policy(&board, &competing_destination).await,
                    destination_state_id: competing_destination,
                    ..request.clone()
                })
                .await,
                Err("workflow_handoff_already_claimed")
            );
            let [(run, prompt, key)] = host.deliveries.lock().unwrap().clone().try_into().unwrap();
            assert_eq!(run, first);
            assert!(prompt.contains("Review this ticket."));
            // This scripted host records deliveries without a provider. Seed
            // the real journal with the phase reached before the reply was lost.
            ticketry_runs::install_chat_journal_schema(database)
                .await
                .unwrap();
            database.execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO t3_thread_commands (command_id, agent_run_id, kind, thread_id, payload_digest, state, created_at, delivery_key)
                 VALUES ('command-keyed', ?, 'dispatch_message', 'thread-keyed', 'digest', 'pending', '2026-12-10T09:30:00Z', ?)",
                [first.into(), key.into()],
            )).await.unwrap();
            let offline = ChatHostSlot::new();
            let replay = || {
                receive_board_workflow_request(
                    database,
                    &offline,
                    board.left.mac_id(),
                    BoardWorkflowRequest {
                        workflow_revision: request.workflow_revision + 100,
                        ..request.clone()
                    },
                )
            };
            assert_eq!(replay().await, Ok(BoardWorkflowOutcome::InFlight));
            database
                .execute_unprepared("UPDATE t3_thread_commands SET state = 'accepted'")
                .await
                .unwrap();
            assert_eq!(replay().await, Ok(BoardWorkflowOutcome::Continued));
            assert_eq!(host.deliveries.lock().unwrap().len(), 1);
            assert!(host.ends.lock().unwrap().is_empty());
        }
    }
    assert!(host.starts.lock().unwrap().is_empty());
    let untouched = agent_run::Entity::find_by_id(second)
        .one(database)
        .await
        .unwrap()
        .unwrap();
    assert!(!untouched.workflow_chat);
    assert!(untouched.ended_at.is_none());
    assert_eq!(board.current_state(&board.right).await, board.waiting);
    if handoff && author_move == AuthorMove::Absent {
        sync(&board.right, &board.left, &mut BoardLink::new()).await;
        let author = board.left.database();
        let input = TransitionWorkItem {
            id: request.issue_id.clone(),
            target_state_id: request.destination_state_id.clone(),
            origin: TransitionOrigin::Human,
        };
        // Sync delivered the owner's edit and revert. Both advance the
        // author's guard, while the final policy and delivery stay the same.
        let refreshed = BoardWorkflowRequest {
            workflow_revision: revision(&board.left, &board.kind).await.as_i64().unwrap() as i32,
            ..request.clone()
        };
        assert_ne!(refreshed.workflow_revision, request.workflow_revision);
        let request = &refreshed;
        let owner_mac = board.right.mac_id();
        let send = |lost_reply| {
            move |owner: String, pinned: BoardWorkflowRequest| {
                let receive = receive(pinned.clone());
                async move {
                    assert_eq!(owner, owner_mac);
                    assert_eq!(&pinned, request);
                    assert_eq!(receive.await, Ok(BoardWorkflowOutcome::Continued));
                    if lost_reply {
                        // A second writer can obtain the author's transaction
                        // while the Board request is in flight.
                        author
                            .execute_unprepared("BEGIN IMMEDIATE; COMMIT;")
                            .await
                            .unwrap();
                        Err("workflow_peer_unavailable")
                    } else {
                        Ok(BoardWorkflowOutcome::Continued)
                    }
                }
            }
        };
        let error = transition_with_board_workflow(author, input.clone(), None, None, send(true))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("Travel Mac"));
        assert_eq!(board.current_state(&board.left).await, board.waiting);
        transition_with_board_workflow(author, input, None, None, send(false))
            .await
            .unwrap();
        assert_eq!(board.current_state(&board.left).await, board.review);
        let attempt = automation_attempt::Entity::find()
            .filter(automation_attempt::Column::IssueId.eq(&request.issue_id))
            .one(author)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(attempt.status, "succeeded");
        assert_eq!(attempt.delivery_mode.as_deref(), Some("continued"));
        assert_eq!(attempt.agent_run_id.as_deref(), Some(first));
        assert!(!attempt.retryable);
        assert_eq!(host.deliveries.lock().unwrap().len(), 1);
    }
}

async fn prepare_workflow_run(
    board: &MoveBoard,
    owner: &BoardBackend,
    ticket_id: &str,
    run_id: &str,
    target_kind: &str,
) {
    RunsServices::new(owner.database().clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: run_id.into(),
                agent_run_id: run_id.into(),
                automation_attempt_id: None,
                request_id: run_id.into(),
                project_id: board.project.clone(),
                issue_id: ticket_id.to_owned(),
                scope: "task".into(),
                provider: Some("codex".into()),
                target_kind: target_kind.into(),
                target_id: ticket_id.to_owned(),
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot {
                cwd: Some(
                    owner
                        .data_directory()
                        .join("repository")
                        .to_string_lossy()
                        .into(),
                ),
                ..RunSnapshot::default()
            },
        })
        .await
        .unwrap();
}

async fn observe_policy(board: &MoveBoard, destination: &str) -> String {
    let database = board.left.database();
    let kind = issue_type::Entity::find_by_id(board.kind.as_str().unwrap().replace('-', ""))
        .one(database)
        .await
        .unwrap()
        .unwrap();
    let destination = state_row::Entity::find_by_id(destination.replace('-', ""))
        .one(database)
        .await
        .unwrap()
        .unwrap();
    let edge = issue_type_transition::Entity::find()
        .filter(issue_type_transition::Column::IssueTypeId.eq(&kind.id))
        .filter(
            issue_type_transition::Column::FromStateId.eq(board
                .waiting
                .as_str()
                .unwrap()
                .replace('-', "")),
        )
        .filter(issue_type_transition::Column::ToStateId.eq(&destination.id))
        .one(database)
        .await
        .unwrap()
        .unwrap();
    let binding = launch_binding::Entity::find()
        .filter(launch_binding::Column::IssueTypeId.eq(&kind.id))
        .filter(launch_binding::Column::StateId.eq(&destination.id))
        .one(database)
        .await
        .unwrap()
        .unwrap();
    BoardWorkflowRequest::observe_policy(&kind, &edge, &destination, &binding)
}
