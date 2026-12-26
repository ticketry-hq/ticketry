use super::super::chat_test_store::{
    add_launch_material, code, count, mark_ended, open, refuse_status_events, text, CHAT, TERMINAL,
};

use super::*;

const RENAMED_FRAMES: &str = "SELECT COUNT(*) FROM runs_status_events
     WHERE event_kind = 'agent_run.terminal_activity'
       AND json_extract(payload, '$.type') = 'renamed'";

#[tokio::test]
async fn a_saved_rename_is_announced_with_the_run_it_changed() {
    let (_directory, database) = open().await;
    add_launch_material(&database).await;

    for run in [CHAT, TERMINAL] {
        let renamed = rename_conversation(&database, run, "  Release plan ")
            .await
            .unwrap();
        assert_eq!(renamed.conversation_title.as_deref(), Some("Release plan"));
        let announced = text(
            &database,
            &format!(
                "SELECT json_extract(payload, '$.run.agent_run_id') || ' ' || project_id
                 FROM runs_status_events WHERE agent_run_id = '{run}'
                   AND json_extract(payload, '$.type') = 'renamed'"
            ),
        )
        .await;
        assert_eq!(
            announced,
            Some(format!("{run} 11111111111111111111111111111111"))
        );
    }
    assert_eq!(count(&database, RENAMED_FRAMES).await, 2);
    let named = text(
        &database,
        "SELECT payload FROM runs_status_events WHERE payload LIKE '%Release plan%'",
    )
    .await;
    assert_eq!(
        named, None,
        "the frame says the title changed, never what it is"
    );
}

#[tokio::test]
async fn a_refused_rename_announces_nothing() {
    let (_directory, database) = open().await;
    add_launch_material(&database).await;
    let blank = rename_conversation(&database, CHAT, " \n")
        .await
        .unwrap_err();
    assert_eq!(code(&blank), "conversation_title_invalid");

    mark_ended(&database).await;
    let ended = rename_conversation(&database, CHAT, "Too late")
        .await
        .unwrap_err();
    assert_eq!(code(&ended), "conversation_title_ineligible");
    assert_eq!(count(&database, RENAMED_FRAMES).await, 0);
}

#[tokio::test]
async fn a_name_that_cannot_be_announced_is_not_saved() {
    let (_directory, database) = open().await;
    add_launch_material(&database).await;
    refuse_status_events(&database).await;
    let error = rename_conversation(&database, CHAT, "Half saved")
        .await
        .unwrap_err();
    assert_eq!(code(&error), "conversation_title_write_failed");
    let title = text(
        &database,
        &format!("SELECT conversation_title FROM agent_runs WHERE id = '{CHAT}'"),
    )
    .await;
    assert_eq!(title, None);
}
