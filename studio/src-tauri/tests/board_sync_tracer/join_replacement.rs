//! A join backs up and replaces the receiving board, then syncs as a member.

use sea_orm::{ConnectionTrait, DbBackend, EntityTrait, Statement};
use serde_json::json;
use ticketry_entities::{issue, project};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::{
    baseline, edit,
    join::{backup_count, join},
    read, sync,
    whole_board::{field, read_suggestion, record_suggestion, source_run_is_absent},
    BoardBackend, BoardLink,
};

#[tokio::test]
async fn a_joined_board_reopens_with_its_ordinary_ticket_counter_restored() {
    let (source, ticket, project_id) = baseline().await;
    let actor = activate_board_sharing(
        source.database(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let mut receiver = BoardBackend::start(250).await;
    let background = field(
        &receiver,
        "{background_setting{value}}",
        json!({}),
        "background_setting",
    )
    .await;
    assert!(background.is_null());
    join(&source, &receiver, &actor.person_id).await;
    let background = field(
        &receiver,
        "{background_setting{value}}",
        json!({}),
        "background_setting",
    )
    .await;
    assert_eq!(background["value"], true);

    let project_id = project_id.replace('-', "");
    let expected = project::Entity::find_by_id(&project_id)
        .one(source.database())
        .await
        .unwrap()
        .unwrap()
        .seq_counter;
    assert!(expected > 0);
    assert_eq!(
        project::Entity::find_by_id(&project_id)
            .one(receiver.database())
            .await
            .unwrap()
            .unwrap()
            .seq_counter,
        expected
    );
    receiver.restart().await;
    assert_eq!(read(&receiver, &ticket).await["name"], "Original");

    // Model a snapshot installed by the earlier join path, which left the
    // counter at its insertion default despite committing the join receipt.
    receiver
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_project SET seq_counter = 0 WHERE id = ?",
            [project_id.clone().into()],
        ))
        .await
        .unwrap();
    receiver.restart().await;
    assert_eq!(read(&receiver, &ticket).await["name"], "Original");
    assert_eq!(
        project::Entity::find_by_id(project_id)
            .one(receiver.database())
            .await
            .unwrap()
            .unwrap()
            .seq_counter,
        expected
    );
}

#[tokio::test]
async fn an_independent_board_is_backed_up_and_replaced_without_copying_module_folders() {
    let (source, ticket, project) = baseline().await;
    let (suggestion, source_run) = record_suggestion(&source, &ticket, &project).await;
    let (joining, old_ticket, _) = baseline().await;
    assert_ne!(ticket, old_ticket);
    edit(&joining, &old_ticket, Some("Old board notes"), None).await;
    field(
        &joining,
        "mutation { update_global_mcp_setup_setting(decision:\"skipped\"){value} }",
        json!({}),
        "update_global_mcp_setup_setting",
    )
    .await;
    let actor = activate_board_sharing(
        source.database(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let private_folder = source.data_directory().join("source-folder-not-shared");
    std::fs::create_dir(&private_folder).unwrap();
    link_module(&source, &ticket, private_folder.to_str().unwrap()).await;
    link_module(
        &joining,
        &old_ticket,
        joining.data_directory().to_str().unwrap(),
    )
    .await;
    edit(&source, &ticket, Some("Shared backlog"), None).await;

    let result = join(&source, &joining, &actor.person_id).await;
    assert_eq!(result.local_mac.mac_id, joining.mac_id());
    assert_eq!(result.local_mac.person_id, actor.person_id);
    assert_eq!(read(&joining, &ticket).await["name"], "Shared backlog");
    assert_eq!(
        read_suggestion(&joining, &suggestion).await["runId"],
        source_run
    );
    assert!(source_run_is_absent(&joining, &source_run).await);
    assert!(issue::Entity::find_by_id(old_ticket.replace('-', ""))
        .one(joining.database())
        .await
        .unwrap()
        .is_none());
    let original = ticketry_work_management::open(&result.backup)
        .await
        .unwrap();
    assert_eq!(
        issue::Entity::find_by_id(old_ticket.replace('-', ""))
            .one(&original)
            .await
            .unwrap()
            .unwrap()
            .name,
        "Old board notes"
    );
    assert_eq!(modules_with_folders(&joining).await, json!([]));
    edit(&joining, &ticket, None, Some("Written after original join")).await;
    let replayed = join(&source, &joining, &actor.person_id).await;
    assert_eq!(replayed.backup, result.backup);
    assert_eq!(backup_count(&joining), 1);
    assert_eq!(
        read(&joining, &ticket).await["description"],
        "Written after original join"
    );
    assert_eq!(
        field(
            &joining,
            "{global_mcp_setup_setting{value}}",
            json!({}),
            "global_mcp_setup_setting"
        )
        .await["value"]["decision"],
        "skipped"
    );
    assert_eq!(
        modules_with_folders(&source)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // A third Mac can join from the second Mac. A later source edit syncs
    // from the preserved starting cursor instead of rewriting the baseline.
    let third = BoardBackend::start(250).await;
    join(&joining, &third, &actor.person_id).await;
    assert_eq!(read(&third, &ticket).await["name"], "Shared backlog");
    assert_eq!(
        read_suggestion(&third, &suggestion).await["runId"],
        source_run
    );
    assert!(source_run_is_absent(&third, &source_run).await);
    edit(&source, &ticket, Some("Edited after join"), None).await;
    sync(&source, &joining, &mut BoardLink::new()).await;
    sync(&source, &joining, &mut BoardLink::new()).await;
    sync(&joining, &third, &mut BoardLink::new()).await;
    assert_eq!(read(&third, &ticket).await["name"], "Edited after join");
}

async fn link_module(board: &BoardBackend, module: &str, path: &str) {
    field(
        board,
        "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
        json!({"m":module,"path":path}),
        "set_module_link",
    )
    .await;
}

async fn modules_with_folders(board: &BoardBackend) -> serde_json::Value {
    field(
        board,
        "{moduleLinks{nodes{moduleId}}}",
        json!({}),
        "moduleLinks",
    )
    .await["nodes"]
        .clone()
}
