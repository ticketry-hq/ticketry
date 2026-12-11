//! CDN-3671: a ticket deleted on one Mac is kept when the other Mac made an
//! unseen change to something the ticket owns or to a ticket beneath it.
//! Design-file cases live in `ticket_delete_design_files`.

use serde_json::{json, Value};
use ticketry_work_management::{record_for_run, RecordSprintSuggestion, SprintStorySuggestion};

use super::{
    baseline, edit,
    relationships::{task, task_type},
    sync,
    ticket_delete::{delete, read},
    ticket_history::history,
    whole_board::field,
    BoardBackend, BoardLink,
};

/// Both boards keep each ticket and show one shared "delete" settlement line
/// naming the deleting Mac.
pub(super) async fn assert_kept(deleting: &BoardBackend, editing: &BoardBackend, ids: &[&str]) {
    for id in ids {
        for board in [deleting, editing] {
            assert!(
                read(board, id).await.is_some(),
                "ticket {id} is kept on both boards"
            );
        }
        let lines = history(editing, id).await;
        assert_eq!(lines, history(deleting, id).await, "history converges");
        assert!(
            lines.iter().any(|line| line["field"] == "delete"
                && line["replacedMacId"] == deleting.mac_id()
                && line["winningMacId"] == editing.mac_id()),
            "{id} says it was deleted on one Mac and kept for the other: {lines:?}"
        );
    }
}

#[tokio::test]
async fn an_unseen_sprint_suggestion_change_keeps_its_deleted_story() {
    let (deleting, module, project) = baseline().await;
    let story_kind = story_type(&deleting, &project).await;
    let story = task(&deleting, &module, &project, &story_kind, "Suggested story").await;
    let story = story.as_str().unwrap().to_owned();
    let suggestion = suggest(&deleting, &module, &story, &project).await;
    let editing = BoardBackend::joined_from(&deleting, 1_000).await;
    deleting.install_sync(&[&editing]).await;

    delete(&deleting, &story).await;
    field(
        &editing,
        r#"mutation($id:String!){update_sprint_suggestion(id:$id, status:"dismissed"){id}}"#,
        json!({"id":suggestion}),
        "update_sprint_suggestion",
    )
    .await;
    assert_only_trigger(&editing, &story, "worktracker_sprint_suggestion").await;
    sync(&deleting, &editing, &mut BoardLink::new()).await;
    assert_kept(&deleting, &editing, &[&story]).await;
    for board in [&deleting, &editing] {
        assert_eq!(
            super::whole_board::read_suggestion(board, &suggestion).await["status"],
            "dismissed"
        );
    }
}

/// The project's Story type, which sprint suggestions may name. Pocock seeds
/// one; the Core edition starts with only the Module type, so the case adds
/// a task-level Story type there.
async fn story_type(board: &BoardBackend, project: &str) -> Value {
    let seeded = field(
        board,
        r#"query($p:String!){worktrackerIssuetype(filters:{projectId:{eq:$p},name:{eq:"Story"},level:{eq:"task"}}){nodes{id}}}"#,
        json!({"p":project}),
        "worktrackerIssuetype",
    )
    .await["nodes"][0]["id"]
        .clone();
    if !seeded.is_null() {
        return seeded;
    }
    field(
        board,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Story",level:"task"}){id}}"#,
        json!({"p":project}),
        "worktrackerIssuetypeCreateOne",
    )
    .await["id"]
        .clone()
}

/// A waiting suggestion naming `story`, recorded for a stopped planning run
/// launched from `planned_from`.
async fn suggest(board: &BoardBackend, planned_from: &str, story: &str, project: &str) -> String {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    let sprint = field(
        board,
        r#"mutation($p:String!){worktrackerSprintCreateOne(data:{projectId:$p,name:"Suggestion sprint"}){id}}"#,
        json!({"p":project}),
        "worktrackerSprintCreateOne",
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let goal = field(
        board,
        r#"mutation($s:String!){create_sprint_goal(sprint_id:$s,text:"Ship it"){id}}"#,
        json!({"s":sprint}),
        "create_sprint_goal",
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let simple = |value: &str| uuid::Uuid::parse_str(value).unwrap().simple().to_string();
    let run = uuid::Uuid::new_v4().simple().to_string();
    for (sql, values) in [
        (
            "INSERT INTO agent_runs(id, issue_id, status, started_at, ended_at, scope)
             VALUES (?, ?, 'stopped', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'exec')",
            vec![run.clone().into(), simple(planned_from).into()],
        ),
        (
            "UPDATE worktracker_sprint SET suggestion_run_id = ? WHERE id = ?",
            vec![run.clone().into(), simple(&sprint).into()],
        ),
    ] {
        board
            .database()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                values,
            ))
            .await
            .unwrap();
    }
    record_for_run(
        board.database(),
        project,
        &run,
        RecordSprintSuggestion {
            sprint_id: sprint,
            goal_id: goal,
            story: SprintStorySuggestion::Existing {
                issue_id: story.to_owned(),
            },
            reason: "The goal needs it".into(),
        },
    )
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn an_unseen_edit_to_an_existing_child_or_grandchild_keeps_the_ancestor_chain() {
    for edit_grandchild in [false, true] {
        let (deleting, module, project) = baseline().await;
        let kind = task_type(&deleting, &project).await;
        let child = task(&deleting, &module, &project, &kind["id"], "Child").await;
        let child = child.as_str().unwrap().to_owned();
        let grandchild = task(&deleting, &child, &project, &kind["id"], "Grandchild").await;
        let grandchild = grandchild.as_str().unwrap().to_owned();
        let editing = BoardBackend::joined_from(&deleting, 1_000).await;
        deleting.install_sync(&[&editing]).await;

        // A ticket with children cannot be deleted, so the Mac removes the
        // whole branch from the bottom up.
        for id in [&grandchild, &child, &module] {
            delete(&deleting, id).await;
        }
        let edited = if edit_grandchild { &grandchild } else { &child };
        edit(&editing, edited, Some("Unseen edit beneath"), None).await;
        sync(&deleting, &editing, &mut BoardLink::new()).await;

        let chain: &[&str] = if edit_grandchild {
            &[&module, &child, &grandchild]
        } else {
            &[&module, &child]
        };
        assert_kept(&deleting, &editing, chain).await;
        for board in [&deleting, &editing] {
            assert_eq!(
                read(board, edited).await.unwrap()["name"],
                "Unseen edit beneath"
            );
            assert!(same_id(&parent(board, &child).await, &module));
            if edit_grandchild {
                assert!(same_id(&parent(board, &grandchild).await, &child));
            }
        }
        // An untouched grandchild settles the same way on both boards.
        assert_eq!(
            read(&deleting, &grandchild).await,
            read(&editing, &grandchild).await
        );
    }
}

#[tokio::test]
async fn an_unseen_module_presentation_change_keeps_its_deleted_module() {
    // A drag reorder also writes the Module's own row; hiding its tab writes
    // only the presentation row.
    let (deleting, module, _) = baseline().await;
    let editing = BoardBackend::joined_from(&deleting, 1_000).await;
    deleting.install_sync(&[&editing]).await;

    delete(&deleting, &module).await;
    field(
        &editing,
        "mutation($m:String!){update_module_presentation(module_id:$m,tab_hidden:true){tabHidden}}",
        json!({"m":module}),
        "update_module_presentation",
    )
    .await;
    assert_only_trigger(&editing, &module, "worktracker_modulepresentation").await;
    sync(&deleting, &editing, &mut BoardLink::new()).await;
    assert_kept(&deleting, &editing, &[&module]).await;
}

/// The editing Mac's journal holds no write to the ticket row itself, only
/// writes to `table`, so the case exercises that table as the keeping edit.
pub(super) async fn assert_only_trigger(editing: &BoardBackend, ticket: &str, table: &str) {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    let count = |sql: &'static str, value: String| async move {
        editing
            .database()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                [editing.mac_id().into(), value.into()],
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get_by_index::<i64>(0)
            .unwrap()
    };
    assert_eq!(
        count(
            "SELECT COUNT(*) FROM board_sync_changes
             WHERE mac_id = ? AND table_name = 'worktracker_issue' AND row_id = ?",
            ticket.replace('-', ""),
        )
        .await,
        0,
        "the editing Mac did not write the ticket row"
    );
    assert!(
        count(
            "SELECT COUNT(*) FROM board_sync_changes WHERE mac_id = ? AND table_name = ?",
            table.to_owned(),
        )
        .await
            > 0,
        "the editing Mac captured its {table} write"
    );
}

async fn parent(board: &BoardBackend, id: &str) -> Value {
    read(board, id).await.unwrap()["parentId"].clone()
}

fn same_id(value: &Value, id: &str) -> bool {
    value
        .as_str()
        .and_then(|raw| uuid::Uuid::parse_str(raw).ok())
        == uuid::Uuid::parse_str(id).ok()
}
