//! A conversation, a T3 chat that belongs to a module and to no ticket, is
//! seen by the other Board Macs: that it runs, where, and how it stands. What
//! is said in it, and the way to it, stay on its own Mac.

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_runs::{
    LaunchIntent, LifecycleFact, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices,
    TerminalFact, TerminalOutcome,
};

use crate::board_run_presence::{
    board_backend::BoardBackend, exchange, field, holdings, paired_boards, PairedBoards,
};

const CHAT: &str = "30bcafa1c0164cf4a4f197a16641ca01";
const TERMINAL: &str = "30bcafa1c0164cf4a4f197a16641ca02";
const PLAN: &str = "30bcafa1c0164cf4a4f197a16641ca03";
const SHELL: &str = "30bcafa1c0164cf4a4f197a16641ca04";
const FIRST_WORDS: &str = "Only Mina's Mini knows these words";
const THREAD: &str = "thread-only-the-mini-knows";

/// Start a run in the module, as every launch without a ticket does.
async fn start(
    board: &BoardBackend,
    boards: (&Value, &str),
    id: &str,
    scope: &str,
    host: RunHostKind,
) {
    let (project, module) = boards;
    let chat = host == RunHostKind::T3Thread;
    RunsServices::new(board.database().clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: id.replace("30bc", "40bc"),
                agent_run_id: id.into(),
                automation_attempt_id: None,
                request_id: format!("start-{id}"),
                project_id: project.as_str().unwrap().replace('-', ""),
                issue_id: module.into(),
                scope: scope.into(),
                provider: (scope != "shell").then(|| "claude".into()),
                target_kind: "module".into(),
                target_id: module.into(),
                policy_reference: None,
                host,
            },
            snapshot: RunSnapshot {
                cwd: Some("/Private/fixture-only".into()),
                initial_prompt: Some(FIRST_WORDS.into()),
                ..RunSnapshot::default()
            },
        })
        .await
        .unwrap();
    if chat {
        // Stand in for the chat host, which records the thread it opened.
        run_sql(
            board,
            "UPDATE agent_runs SET t3_environment_id = 'environment-of-the-mini', t3_thread_id = ?
             WHERE id = ?",
            [&format!("{THREAD}-{id}"), id],
        )
        .await;
    }
}

async fn run_sql<const N: usize>(board: &BoardBackend, sql: &str, values: [&str; N]) {
    board
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            values.map(Into::into),
        ))
        .await
        .unwrap();
}

async fn ask(board: &BoardBackend, id: &str, occurred_at: &str) {
    RunsServices::new(board.database().clone())
        .lifecycle()
        .apply_lifecycle_fact(LifecycleFact {
            agent_run_id: id.into(),
            kind: "awaiting_input".into(),
            occurred_at: occurred_at.into(),
            provider_session_id: None,
        })
        .await
        .unwrap();
}

async fn end(board: &BoardBackend, id: &str, outcome: TerminalOutcome) {
    RunsServices::new(board.database().clone())
        .lifecycle()
        .apply_terminal_fact(TerminalFact {
            agent_run_id: id.into(),
            outcome,
            occurred_at: "2099-01-02T00:00:00Z".into(),
            exit_code: None,
        })
        .await
        .unwrap();
}

async fn lose(board: &BoardBackend, peer: &BoardBackend) {
    ticketry_board_sync::mark_peer_unreachable(board.database(), &board.events(), peer.mac_id())
        .await
        .unwrap();
}

#[tokio::test]
async fn another_mac_sees_a_conversation_until_it_ends_and_nothing_said_in_it() {
    let PairedBoards {
        left: mini,
        right: book,
        project,
        module,
        ..
    } = paired_boards().await;
    let place = (&project, module.as_str());
    start(&mini, place, CHAT, "instant", RunHostKind::T3Thread).await;
    start(&mini, place, TERMINAL, "instant", RunHostKind::Terminal).await;
    start(&mini, place, PLAN, "plan", RunHostKind::T3Thread).await;
    start(&mini, place, SHELL, "shell", RunHostKind::Terminal).await;
    exchange(&mini, &book).await;

    let [chat]: [Value; 1] = holdings(&book, &project).await.try_into().unwrap();
    let id = format!("board:{}:{CHAT}", mini.mac_id());
    assert_eq!(chat["agent_run_id"], id);
    assert!(chat["task_id"].is_null());
    assert_eq!(chat["module_id"].as_str().unwrap().replace('-', ""), module);
    // Another Mac reports every run under this scope; the missing ticket tells.
    assert_eq!(chat["scope"], "task");
    assert_eq!(chat["host"], "t3_thread");
    assert_eq!(chat["agent"], "claude");
    assert_eq!(chat["workflow_chat"], false);
    let location = &chat["board_location"];
    assert_eq!(location["mac_name"], "Mini");
    assert_eq!(location["remote"], true);
    assert_eq!(location["last_known"], false);
    assert!(location["t3_environment_id"].is_null());
    assert!(location["t3_thread_id"].is_null());

    // Neither its words nor the way to them left the Mini.
    for private in [FIRST_WORDS, THREAD, "environment-of-the-mini", "/Private/"] {
        let crossed = book
            .database()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM board_run_presence WHERE instr(json_array(
                    agent, launch_model, launch_state, t3_environment_id, t3_thread_id), ?1)
                 UNION ALL SELECT 1 FROM board_sync_changes WHERE instr(row_json, ?1)",
                [private.into()],
            ))
            .await
            .unwrap();
        assert!(crossed.is_none(), "{private}");
    }
    assert_eq!(
        ticketry_runs::board_chat_route(book.database(), book.mac_id(), &id)
            .await
            .unwrap(),
        None,
    );
    assert_eq!(
        ticketry_runs::remote_workflow_mac(book.database(), &module)
            .await
            .unwrap(),
        None,
    );

    let mut feed = book.status(project.as_str().unwrap(), None);
    let snapshot = feed.next().await;
    assert_eq!(snapshot["runs"][0]["agent_run_id"], id);
    assert_eq!(snapshot["runs"].as_array().unwrap().len(), 1);
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");

    ask(&mini, CHAT, "2099-01-01T00:00:00Z").await;
    ask(&mini, TERMINAL, "2099-01-01T00:00:00Z").await;
    exchange(&mini, &book).await;
    let asked = feed.next().await;
    assert_eq!(asked["event_kind"], "agent_run.lifecycle");
    assert!(asked["work_item_id"].is_null());
    assert_eq!(asked["payload"]["run"]["agent_run_id"], id);
    assert_eq!(asked["payload"]["run"]["state"], "needs_input");
    assert!(asked["payload"]["run"]["task_id"].is_null());

    lose(&book, &mini).await;
    let lost_sight = feed.next().await;
    assert_eq!(lost_sight["payload"]["run"]["state"], "needs_input");
    assert_eq!(
        lost_sight["payload"]["run"]["board_location"]["last_known"],
        true
    );

    end(&mini, CHAT, TerminalOutcome::Exited).await;
    exchange(&mini, &book).await;
    let back = feed.next().await;
    assert_eq!(
        back["payload"]["run"]["board_location"]["last_known"],
        false
    );
    let ended = feed.next().await;
    assert_eq!(ended["event_kind"], "agent_run.terminal");
    assert_eq!(ended["payload"]["run"]["agent_run_id"], id);
    assert_eq!(ended["payload"]["state"], "exited");
    // Its Mac keeps the ended chat. No snapshot here carries it any longer.
    assert!(holdings(&book, &project).await.is_empty());
}

#[tokio::test]
async fn a_lost_or_closed_conversation_and_one_without_its_module_leave_the_other_mac() {
    let PairedBoards {
        left: mini,
        right: book,
        project,
        module,
        task,
    } = paired_boards().await;
    let place = (&project, module.as_str());
    let [lost, closed, orphan] = [CHAT, TERMINAL, PLAN];
    for id in [lost, closed, orphan] {
        start(&mini, place, id, "instant", RunHostKind::T3Thread).await;
    }
    exchange(&mini, &book).await;
    assert_eq!(holdings(&book, &project).await.len(), 3);

    end(&mini, lost, TerminalOutcome::Lost).await;
    end(&mini, closed, TerminalOutcome::Terminated).await;
    run_sql(
        &mini,
        "UPDATE agent_runs SET closed_at = '2099-01-02T00:00:00Z' WHERE id = ?",
        [closed],
    )
    .await;
    exchange(&mini, &book).await;
    let [left_over]: [Value; 1] = holdings(&book, &project).await.try_into().unwrap();
    assert_eq!(left_over["board_location"]["source_run_id"], orphan);

    // The Book no longer has the module, and has not told the Mini. Later
    // facts about its chat are taken and shown nowhere.
    run_sql(&book, "UPDATE board_sync_clock SET applying = 1", []).await;
    for item in [&task, &module] {
        field(
            &book,
            "mutation($id:String!){delete_work_item(id:$id)}",
            json!({ "id": item }),
            "delete_work_item",
        )
        .await;
    }
    run_sql(&book, "UPDATE board_sync_clock SET applying = 0", []).await;
    ask(&mini, orphan, "2099-01-01T00:00:00Z").await;
    exchange(&mini, &book).await;
    lose(&book, &mini).await;
    assert!(holdings(&book, &project).await.is_empty());
}

#[tokio::test]
async fn a_conversation_that_was_waiting_before_the_update_is_seen_after_it() {
    let PairedBoards {
        left: mut mini,
        right: book,
        project,
        module,
        ..
    } = paired_boards().await;
    // The version before this one observed ticket runs only.
    for operation in ["INSERT", "UPDATE"] {
        run_sql(
            &mini,
            &format!("DROP TRIGGER board_run_observe_{operation}"),
            [],
        )
        .await;
    }
    start(
        &mini,
        (&project, &module),
        CHAT,
        "instant",
        RunHostKind::T3Thread,
    )
    .await;
    exchange(&mini, &book).await;
    assert!(holdings(&book, &project).await.is_empty());

    mini.restart().await;
    exchange(&mini, &book).await;
    assert_eq!(holdings(&book, &project).await.len(), 1);
}
