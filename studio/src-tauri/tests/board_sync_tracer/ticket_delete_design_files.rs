//! CDN-3671: a ticket deleted on one Mac is kept when the other Mac scanned
//! an unseen design file for it: a shared file, or one over the board limit
//! that writes only an "oversized" history line.

use serde_json::json;
use ticketry_board_sync::MAX_BOARD_FILE_BYTES;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::{
    attachments::exchange,
    baseline,
    relationships::{task, task_type},
    ticket_delete::delete,
    ticket_delete_dependents::{assert_kept, assert_only_trigger},
    ticket_history::history,
    whole_board::field,
    BoardBackend,
};

/// Two joined boards that both hold one task inside a linked Module, with the
/// task already deleted on the first board and its design folder created on
/// the second.
struct DeletedWithFolder {
    deleting: BoardBackend,
    editing: BoardBackend,
    ticket: String,
    root: std::path::PathBuf,
    documents: ticketry_documents::DocumentsService,
}

impl DeletedWithFolder {
    async fn start() -> Self {
        let (deleting, module, project) = baseline().await;
        let kind = task_type(&deleting, &project).await;
        let ticket = task(&deleting, &module, &project, &kind["id"], "Designed task").await;
        let ticket = ticket.as_str().unwrap().to_owned();
        let person = activate_board_sharing(
            deleting.database(),
            "Deleting Mac",
            BoardPersonChoice::new_person("Alex"),
        )
        .await
        .unwrap();
        let editing = BoardBackend::start(3_000).await;
        super::join::join(&deleting, &editing, &person.person_id).await;
        exchange(&deleting, &editing).await;

        delete(&deleting, &ticket).await;
        let folder = editing.data_directory().join("module-folder");
        std::fs::create_dir(&folder).unwrap();
        field(
            &editing,
            "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
            json!({"m":module,"path":folder}),
            "set_module_link",
        )
        .await;
        let documents = ticketry_documents::DocumentsService::new(editing.database().clone());
        let scope = ticketry_documents::TaskRegistryScope {
            task_id: ticket.clone(),
            project_id: Some(project),
            module_id: Some(module),
        };
        let root = documents.board_task_root(&scope).await.unwrap();
        std::fs::create_dir_all(&root).unwrap();
        Self {
            deleting,
            editing,
            ticket,
            root,
            documents,
        }
    }

    /// One design-file scan on the editing Mac.
    async fn scan(&self) {
        ticketry_workspace_runtime::reconcile_board_design_files(
            self.editing.database(),
            &self.documents,
            &ticketry_board_sync::BoardBlobStore::new(self.editing.data_directory()),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn an_unseen_design_file_keeps_its_deleted_ticket() {
    let boards = DeletedWithFolder::start().await;
    let (deleting, editing, ticket) = (&boards.deleting, &boards.editing, &boards.ticket);
    std::fs::write(boards.root.join("SPEC.md"), b"# Unseen design\n").unwrap();
    boards.scan().await;
    assert_eq!(design_files(editing, ticket).await, 1);
    assert_only_trigger(editing, ticket, "board_design_file").await;

    exchange(deleting, editing).await;
    assert_kept(deleting, editing, &[ticket]).await;
    assert_eq!(design_files(deleting, ticket).await, 1);
}

/// An oversized design file stays on its Mac and writes only a history line,
/// so the unseen history row alone keeps the deleted ticket.
#[tokio::test]
async fn an_unseen_history_line_alone_keeps_its_deleted_ticket() {
    let boards = DeletedWithFolder::start().await;
    let (deleting, editing, ticket) = (&boards.deleting, &boards.editing, &boards.ticket);
    let too_large = vec![b'A'; MAX_BOARD_FILE_BYTES as usize + 1];
    std::fs::write(boards.root.join("screenshot.png"), too_large).unwrap();
    boards.scan().await;
    assert_eq!(design_files(editing, ticket).await, 0);
    assert_only_trigger(editing, ticket, "worktracker_ticket_history").await;
    assert_eq!(
        journal_count(editing, "board_design_file").await,
        0,
        "the oversized file wrote no design-file row"
    );

    exchange(deleting, editing).await;
    assert_kept(deleting, editing, &[ticket]).await;
    for board in [deleting, editing] {
        let oversized: Vec<_> = history(board, ticket)
            .await
            .into_iter()
            .filter(|line| line["kind"] == "file_too_large")
            .collect();
        assert_eq!(oversized.len(), 1, "{oversized:?}");
        assert_eq!(oversized[0]["field"], "design_file:screenshot.png");
        assert_eq!(oversized[0]["winningMacId"], editing.mac_id());
    }
}

async fn design_files(board: &BoardBackend, ticket: &str) -> u64 {
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
    ticketry_entities::BoardDesignFileEntity::find()
        .filter(
            ticketry_entities::BoardDesignFileColumn::TaskId
                .is_in([ticket.replace('-', ""), ticket.to_owned()]),
        )
        .count(board.database())
        .await
        .unwrap()
}

/// Writes the board's own Mac captured to `table`.
async fn journal_count(board: &BoardBackend, table: &str) -> i64 {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    board
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT COUNT(*) FROM board_sync_changes WHERE mac_id = ? AND table_name = ?",
            [board.mac_id().into(), table.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<i64>(0)
        .unwrap()
}
