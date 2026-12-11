use sea_orm::{EntityTrait, PaginatorTrait};
use serde_json::json;
use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::{DocumentFactRecorder, DocumentsService, TaskRegistryScope};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;
use ticketry_workspace_runtime::{
    reconcile_board_design_files, synchronize_board_workspace, watch_board_design_files, GitPort,
};

use super::{
    attachments::exchange, baseline, edit, join::join, whole_board::field, BoardBackend, BoardLink,
};

#[tokio::test]
async fn waits_for_a_module_folder_then_registers_received_design_documents() {
    let (source, module, project) = baseline().await;
    let kind = field(&source,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Design file task",level:"task"}){id}}"#,
        json!({"p":project}), "worktrackerIssuetypeCreateOne").await["id"].clone();
    let task = field(&source,
        r#"mutation($p:String!,$t:String!,$m:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:"Design files"){id}}"#,
        json!({"p":project,"t":kind,"m":module}), "create_work_item").await["id"].as_str().unwrap().to_owned();
    let source_folder = source.data_directory().join("module-folder");
    std::fs::create_dir(&source_folder).unwrap();
    set_folder(&source, &module, &source_folder).await;
    let person = activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let source_documents = documents(&source);
    let scope = TaskRegistryScope {
        task_id: task,
        project_id: Some(project),
        module_id: Some(module.clone()),
    };
    let root = source_documents.board_task_root(&scope).await.unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("SPEC.md"), b"# Shared spec\n").unwrap();
    std::fs::write(root.join("TRACKED.md"), b"# Use Git\n").unwrap();
    std::fs::create_dir(root.join("Earlier")).unwrap();
    std::fs::write(root.join("Earlier/NOTE.md"), b"# Another shared file\n").unwrap();
    let git = GitPort::new();
    assert!(
        git.run(&["init", "-q"], &source_folder)
            .await
            .unwrap()
            .succeeded
    );
    let tracked = root.join("TRACKED.md");
    assert!(
        git.run(&["add", "--", tracked.to_str().unwrap()], &source_folder)
            .await
            .unwrap()
            .succeeded
    );
    let watch = {
        let commands = source.database().clone();
        let documents = source_documents.clone();
        let data_directory = source.data_directory().to_owned();
        tokio::spawn(async move {
            watch_board_design_files(&commands, &documents, &data_directory).await;
        })
    };
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            if ticketry_entities::BoardDesignFileEntity::find()
                .count(source.database())
                .await
                .unwrap()
                == 2
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the board watcher discovers an idle ticket's design file");
    watch.abort();
    let _ = watch.await;

    let peer = BoardBackend::start(3_000).await;
    join(&source, &peer, &person.person_id).await;
    exchange(&source, &peer).await;
    let peer_documents = documents(&peer);
    reconcile(&peer, &peer_documents).await;
    assert!(peer_documents.board_task_root(&scope).await.is_none());
    assert!(peer_documents
        .refresh_task(scope.clone())
        .await
        .unwrap()
        .is_empty());

    let peer_folder = peer.data_directory().join("different-module-folder");
    std::fs::create_dir(&peer_folder).unwrap();
    set_folder(&peer, &module, &peer_folder).await;
    let peer_root = peer_documents.board_task_root(&scope).await.unwrap();
    std::fs::create_dir_all(&peer_root).unwrap();
    std::fs::write(
        peer_root.join("Earlier"),
        b"a local file blocks that directory",
    )
    .unwrap();
    reconcile(&peer, &peer_documents).await;
    let entries = peer_documents.refresh_task(scope.clone()).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].rel_path, "SPEC.md");
    let body = peer_documents
        .read_asset(&entries[0].id, "SPEC.md")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(body.bytes, b"# Shared spec\n");
    assert!(!peer_documents
        .board_task_root(&scope)
        .await
        .unwrap()
        .join("TRACKED.md")
        .exists());

    assert_eq!(
        std::fs::read(peer_root.join("Earlier")).unwrap(),
        b"a local file blocks that directory"
    );
    source.set_clock_millis(4_000).await;
    peer.set_clock_millis(6_000).await;
    std::fs::write(root.join("SPEC.md"), b"# Source offline edit\n").unwrap();
    std::fs::write(peer_root.join("SPEC.md"), b"# Later peer edit\n").unwrap();
    let mut link = BoardLink::new();
    let mut opened = super::link_choice::open(&source, &peer, &mut link).await;
    let source_events = source.events();
    let peer_events = peer.events();
    let source_files = BoardBlobStore::new(source.data_directory());
    let peer_files = BoardBlobStore::new(peer.data_directory());
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        tokio::try_join!(
            synchronize_board_workspace(
                source.database(),
                &source_events,
                &source_documents,
                &source_files,
                peer.mac_id(),
                &mut opened.left,
            ),
            synchronize_board_workspace(
                peer.database(),
                &peer_events,
                &peer_documents,
                &peer_files,
                source.mac_id(),
                &mut opened.right,
            ),
        )
        .unwrap();
    })
    .await
    .unwrap();
    opened.close().await;
    for (board, root) in [(&source, &root), (&peer, &peer_root)] {
        assert_eq!(
            std::fs::read(root.join("SPEC.md")).unwrap(),
            b"# Later peer edit\n"
        );
        let history = field(board,
            "query($id:String!){worktrackerTicketHistory(filters:{issueId:{eq:$id}}){nodes{kind field}}}",
            json!({"id":scope.task_id.replace('-', "")}), "worktrackerTicketHistory").await;
        assert_eq!(
            history["nodes"],
            json!([{ "kind": "settlement", "field": "design_file:SPEC.md" }])
        );
    }
    let losing_digest = ticketry_documents::digest(b"# Source offline edit\n");
    assert_eq!(
        BoardBlobStore::new(source.data_directory())
            .read(&losing_digest)
            .unwrap(),
        b"# Source offline edit\n"
    );

    let huge = root.join("Record stays local.md");
    std::fs::File::create(&huge)
        .unwrap()
        .set_len(ticketry_board_sync::MAX_BOARD_FILE_BYTES + 1)
        .unwrap();
    reconcile(&source, &source_documents).await;
    exchange(&source, &peer).await;
    assert!(!peer_root.join("Record stays local.md").exists());
    let history = field(&peer,
        "query($id:String!){worktrackerTicketHistory(filters:{issueId:{eq:$id}}){nodes{kind field}}}",
        json!({"id":scope.task_id.replace('-', "")}), "worktrackerTicketHistory").await;
    assert!(history["nodes"].as_array().unwrap().contains(&json!({
        "kind": "file_too_large", "field": "design_file:Record stays local.md"
    })));

    source.set_clock_millis(31 * 24 * 60 * 60 * 1000).await;
    exchange(&source, &peer).await;
    assert!(BoardBlobStore::new(source.data_directory())
        .read(&losing_digest)
        .is_err());
    assert_eq!(
        std::fs::read(root.join("SPEC.md")).unwrap(),
        b"# Later peer edit\n"
    );

    let stale_folder = peer.data_directory().join("an-existing-module-copy");
    std::fs::create_dir(&stale_folder).unwrap();
    set_folder(&peer, &module, &stale_folder).await;
    let stale_root = peer_documents.board_task_root(&scope).await.unwrap();
    std::fs::create_dir_all(&stale_root).unwrap();
    std::fs::write(stale_root.join("SPEC.md"), b"# Stale local spec\n").unwrap();
    reconcile(&peer, &peer_documents).await;
    exchange(&source, &peer).await;
    reconcile(&source, &source_documents).await;
    assert_eq!(
        std::fs::read(stale_root.join("SPEC.md")).unwrap(),
        b"# Stale local spec\n"
    );
    assert_eq!(
        std::fs::read(root.join("SPEC.md")).unwrap(),
        b"# Later peer edit\n"
    );
    // A later pass still keeps the differing copy and does not publish it.
    reconcile(&peer, &peer_documents).await;
    exchange(&source, &peer).await;
    reconcile(&source, &source_documents).await;
    assert_eq!(
        std::fs::read(stale_root.join("SPEC.md")).unwrap(),
        b"# Stale local spec\n"
    );
    assert_eq!(
        std::fs::read(root.join("SPEC.md")).unwrap(),
        b"# Later peer edit\n"
    );
    // The kept copy rejoins sync: the next shared version replaces it.
    std::fs::write(root.join("SPEC.md"), b"# Source follow-up\n").unwrap();
    reconcile(&source, &source_documents).await;
    exchange(&source, &peer).await;
    reconcile(&peer, &peer_documents).await;
    assert_eq!(
        std::fs::read(stale_root.join("SPEC.md")).unwrap(),
        b"# Source follow-up\n"
    );

    // Choosing a folder starts a pass at once: the watcher's first scan has
    // already run, and the next one is ten seconds away.
    let peer_watch = {
        let commands = peer.database().clone();
        let documents = peer_documents.clone();
        let data_directory = peer.data_directory().to_owned();
        tokio::spawn(async move {
            watch_board_design_files(&commands, &documents, &data_directory).await;
        })
    };
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let relocated = peer.data_directory().join("relocated-module-folder");
    std::fs::create_dir(&relocated).unwrap();
    set_folder(&peer, &module, &relocated).await;
    let relocated_root = peer_documents.board_task_root(&scope).await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while std::fs::read(relocated_root.join("SPEC.md"))
            .ok()
            .as_deref()
            != Some(b"# Source follow-up\n".as_slice())
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("choosing a Module folder delivers its pending files at once");
    assert!(relocated_root
        .canonicalize()
        .unwrap()
        .starts_with(relocated.canonicalize().unwrap()));
    peer_watch.abort();
    let _ = peer_watch.await;
    exchange(&source, &peer).await;
    reconcile(&source, &source_documents).await;
    assert_eq!(
        std::fs::read(root.join("SPEC.md")).unwrap(),
        b"# Source follow-up\n"
    );

    assert!(registered_spec(&source, &scope.task_id).await.is_string());
    assert_eq!(
        field(
            &source,
            "mutation($id:String!){delete_work_item(id:$id)}",
            json!({"id":scope.task_id}),
            "delete_work_item",
        )
        .await,
        true
    );
    assert!(registered_spec(&source, &scope.task_id).await.is_null());
    edit(&peer, &scope.task_id, None, Some("Kept design files")).await;
    exchange(&source, &peer).await;
    reconcile(&source, &source_documents).await;
    let restored = registered_spec(&source, &scope.task_id).await;
    let body = source_documents
        .read_asset(restored.as_str().unwrap(), "SPEC.md")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(body.bytes, b"# Source follow-up\n");
}

async fn registered_spec(board: &BoardBackend, task: &str) -> serde_json::Value {
    let id = uuid::Uuid::parse_str(task)
        .unwrap()
        .hyphenated()
        .to_string();
    field(
        board,
        r#"query($task:String!){designDocuments(filters:{taskId:{eq:$task},relPath:{eq:"SPEC.md"}}){nodes{id}}}"#,
        json!({"task":id}),
        "designDocuments",
    )
    .await["nodes"][0]["id"].clone()
}

fn documents(board: &BoardBackend) -> DocumentsService {
    DocumentsService::new(board.database().clone())
        .publishing(Some(DocumentFactRecorder::new(board.events())))
}

async fn reconcile(board: &BoardBackend, service: &DocumentsService) {
    reconcile_board_design_files(
        board.database(),
        service,
        &BoardBlobStore::new(board.data_directory()),
    )
    .await
    .unwrap();
}

async fn set_folder(board: &BoardBackend, module: &str, folder: &std::path::Path) {
    field(
        board,
        "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
        json!({"m":module,"path":folder}),
        "set_module_link",
    )
    .await;
}
