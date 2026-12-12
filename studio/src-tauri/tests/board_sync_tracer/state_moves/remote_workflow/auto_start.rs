use super::*;

#[tokio::test]
async fn handoff_with_auto_start_off_moves_without_contacting_the_owner() {
    let board = MoveBoard::start().await;
    let author = ticketry_settings::assign_board_person(
        board.left.database(),
        "Office Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    ticketry_settings::assign_board_person(
        board.right.database(),
        "Travel Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    field(
        &board.left,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:true,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.waiting,"b":board.review,"r":revision(&board.left, &board.kind).await}),
        "create_issue_type_transition",
    ).await;
    field(
        &board.left,
        r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Review this ticket.",auto_start:false){autoStart}}"#,
        json!({"t":board.kind,"s":board.review,"r":revision(&board.left, &board.kind).await}),
        "upsert_issue_type_launch_binding",
    ).await;
    board.move_on(&board.left, &board.waiting).await;

    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;
    let ticket = board.id.as_str().unwrap().replace('-', "");
    let run = "19810656a5364ec6b10675c6dfa94142";
    prepare_workflow_run(&board, &board.right, &ticket, run, "automation").await;
    sync(&board.left, &board.right, &mut link).await;
    let (slot, host) = chat_host_fake::ready_slot();
    host.set_standing(run, RunStanding::Live);
    let request = BoardWorkflowRequest {
        person_id: author.person_id,
        issue_id: ticket.clone(),
        run_id: run.into(),
        from_state_id: board.waiting.as_str().unwrap().replace('-', ""),
        destination_state_id: board.review.as_str().unwrap().replace('-', ""),
        source_state_stamp: work_item_state_stamp(board.left.database(), &ticket)
            .await
            .unwrap(),
        workflow_revision: revision(&board.left, &board.kind).await.as_i64().unwrap() as i32,
        policy_observation: observe_policy(&board, board.review.as_str().unwrap()).await,
        action: BoardWorkflowAction::Continue,
    };
    assert_eq!(
        receive_board_workflow_request(board.right.database(), &slot, board.left.mac_id(), request)
            .await,
        Err("workflow_edge_unavailable"),
    );
    assert!(host.deliveries.lock().unwrap().is_empty());

    board.left.board_workflow_slot().install(|_, _| async {
        panic!("a move with auto-start off must not contact the chat owner");
    });
    board.move_on(&board.left, &board.review).await;
    assert_eq!(board.current_state(&board.left).await, board.review);
    assert!(agent_run::Entity::find_by_id(run)
        .one(board.right.database())
        .await
        .unwrap()
        .unwrap()
        .ended_at
        .is_none());
}
