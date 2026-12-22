//! CDN-3693: independent Git observations and explicit T3 adoption cross the board link.

#[path = "common/board_backend/mod.rs"]
mod board_backend;

use std::{path::Path, process::Command};

use board_backend::{BoardBackend, BoardLink};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::{json, Value};
use ticketry_entities::worktree;

const REMOTE: &str =
    "https://fixture-user:fixture-password@git.example/project/repo.git?token=fixture-token";

const OBSERVED: &str = r#"{
    boardWorktreePresence { nodes { boardMacId worktreeId taskId moduleId available branch headCommit origin } }
    boardModuleFolderPresence { nodes { boardMacId moduleId available repositoryAddress } }
}"#;

async fn field(board: &BoardBackend, query: &str, variables: Value, name: &str) -> Value {
    let response = board.graphql(query, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"][name].clone()
}

fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(arguments)
        .env("GIT_AUTHOR_NAME", "Board fixture")
        .env("GIT_AUTHOR_EMAIL", "board@example.invalid")
        .env("GIT_COMMITTER_NAME", "Board fixture")
        .env("GIT_COMMITTER_EMAIL", "board@example.invalid")
        .output()
        .expect("run fixture Git");
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

async fn create_task(
    board: &BoardBackend,
    project: &Value,
    module: &Value,
    task_kind: &Value,
    name: &str,
) -> Value {
    field(
        board,
        "mutation($project:String!,$module:String!,$type:String!,$name:String!){create_work_item(project_id:$project,parent_id:$module,issue_type_id:$type,name:$name){id}}",
        json!({"project": project, "module": module, "type": task_kind, "name": name}),
        "create_work_item",
    )
    .await["id"]
        .clone()
}

async fn create_checkout(
    board: &BoardBackend,
    module: &Value,
    task: &Value,
    repo: &Path,
    tag: &str,
) -> Value {
    std::fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["commit", "-q", "--allow-empty", "-m", tag]);
    git(repo, &["remote", "add", "origin", REMOTE]);
    // Creation fetches the remote. Keep the recorded address, but answer it
    // from an empty local repository instead of the network.
    let bare = repo.with_extension("git");
    let bare = bare.to_str().unwrap();
    git(repo, &["init", "-q", "--bare", bare]);
    git(repo, &["config", &format!("url.{bare}.insteadOf"), REMOTE]);
    field(
        board,
        "mutation($module:String!,$path:String!){set_module_link(module_id:$module,link:{path:$path}){moduleId}}",
        json!({"module":module,"path":repo}),
        "set_module_link",
    ).await;
    index_checkout(board, task).await
}

async fn index_checkout(board: &BoardBackend, task: &Value) -> Value {
    let created = field(
        board,
        "mutation($task:String!,$operation:String!){worktree_create(task_id:$task,operation_id:$operation){kind branch path}}",
        json!({"task":task,"operation":uuid::Uuid::new_v4().to_string()}),
        "worktree_create",
    ).await;
    assert_eq!(created["kind"], "worktree");
    created
}

async fn exchange(left: &BoardBackend, right: &BoardBackend, link: &mut BoardLink) {
    let (mut a, mut b) = link.restore();
    let left_events = left.events();
    let right_events = right.events();
    let left_documents = ticketry_documents::DocumentsService::new(left.database().clone());
    let right_documents = ticketry_documents::DocumentsService::new(right.database().clone());
    let left_files = ticketry_board_sync::BoardBlobStore::new(left.data_directory());
    let right_files = ticketry_board_sync::BoardBlobStore::new(right.data_directory());
    tokio::try_join!(
        ticketry_workspace_runtime::synchronize_board_workspace(
            left.database(),
            &left_events,
            &left_documents,
            &left_files,
            right.mac_id(),
            &mut a,
        ),
        ticketry_workspace_runtime::synchronize_board_workspace(
            right.database(),
            &right_events,
            &right_documents,
            &right_files,
            left.mac_id(),
            &mut b,
        ),
    )
    .unwrap();
    link.cut().await;
}

async fn task_presence(board: &BoardBackend, task_id: &str) -> Vec<Value> {
    field(board, OBSERVED, json!({}), "boardWorktreePresence").await["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["taskId"] == task_id)
        .cloned()
        .collect()
}

async fn replicates_explicit_t3_adoption_and_unlink(
    owner: &BoardBackend,
    peer: &BoardBackend,
    link: &mut BoardLink,
    task_id: &str,
    repository: &Path,
) {
    const BRANCH: &str = "t3/board-adoption-fixture";
    let checkout = repository.with_file_name("t3-checkout");
    let checkout_path = checkout.to_str().unwrap();
    git(
        repository,
        &["worktree", "add", "-q", "-b", BRANCH, checkout_path],
    );
    let checkout = checkout.canonicalize().unwrap();
    let checkout_path = checkout.to_str().unwrap();
    git(&checkout, &["commit", "-qm", "T3 work", "--allow-empty"]);
    let head = git(&checkout, &["rev-parse", "HEAD"]);
    let registrations = git(repository, &["worktree", "list", "--porcelain"]);

    let operations = owner.worktree_operations();
    let preview = operations
        .preview_t3_adoption(task_id, &checkout)
        .await
        .unwrap();
    assert_eq!(preview.checkout_path, checkout_path);
    assert_eq!(preview.branch, BRANCH);
    assert_eq!(preview.head, head);
    let local_before = operations.status_service().status(task_id).await.unwrap();
    assert_eq!(local_before.kind, "none");
    exchange(owner, peer, link).await;
    let before = task_presence(peer, task_id).await;
    assert!(before.is_empty(), "{before:?}");

    let adoption_id = uuid::Uuid::new_v4().to_string();
    let adopted = operations
        .adopt_t3_worktree(task_id, &checkout, &preview, &adoption_id)
        .await
        .unwrap();
    assert_eq!(adopted.kind, "worktree");
    assert!(adopted.adopted_from_t3);
    assert_eq!(adopted.branch.as_deref(), Some(BRANCH));
    assert_eq!(adopted.path.as_deref(), Some(checkout_path));

    exchange(owner, peer, link).await;
    let present = task_presence(peer, task_id).await;
    assert_eq!(present.len(), 1, "{present:?}");
    let published = &present[0];
    assert_eq!(published["boardMacId"], owner.mac_id());
    assert_eq!(published["available"], true);
    assert_eq!(published["origin"], "t3");
    assert_eq!(published["branch"], BRANCH);
    assert_eq!(published["headCommit"], head);
    assert!(
        !published.to_string().contains(checkout_path),
        "{published}"
    );
    let worktree_id = published["worktreeId"].as_str().unwrap();
    let peer_status = peer
        .worktree_operations()
        .status_service()
        .status(task_id)
        .await
        .unwrap();
    assert_eq!(peer_status.kind, "none");
    assert!(peer_status.path.is_none());

    let untracked_file = checkout.join("local-notes.txt");
    std::fs::write(&untracked_file, "keep this work").unwrap();
    let unlinked = operations
        .unlink_t3_worktree(task_id, &uuid::Uuid::new_v4().to_string())
        .await
        .unwrap();
    assert_eq!(unlinked.kind, "none");
    assert!(unlinked.path.is_none());
    exchange(owner, peer, link).await;
    let absent = task_presence(peer, task_id).await;
    assert_eq!(absent.len(), 1, "{absent:?}");
    assert_eq!(absent[0]["boardMacId"], owner.mac_id());
    assert_eq!(absent[0]["worktreeId"], worktree_id);
    assert_eq!(absent[0]["available"], false);
    assert_eq!(
        std::fs::read_to_string(untracked_file).unwrap(),
        "keep this work"
    );
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), head);
    let branch_ref = format!("refs/heads/{BRANCH}");
    assert_eq!(git(repository, &["rev-parse", &branch_ref]), head);
    assert_eq!(
        git(repository, &["worktree", "list", "--porcelain"]),
        registrations
    );
}

#[tokio::test]
async fn tracks_same_branch_on_each_mac_and_carries_head_and_removal_without_paths() {
    let fixture = tempfile::tempdir().unwrap();
    std::env::set_var("MUXED_WORKTREES_DIR", fixture.path().join("worktrees"));
    let left = BoardBackend::start(1000).await;
    let catalogue = left
        .graphql(
            "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id level name}}}",
            json!({}),
        )
        .await;
    assert!(catalogue["errors"].is_null(), "{catalogue}");
    let project = &catalogue["data"]["worktrackerProject"]["nodes"][0]["id"];
    let kinds = catalogue["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap();
    let module_kind = &kinds.iter().find(|kind| kind["level"] == "module").unwrap()["id"];
    let task_kind = field(
        &left,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Presence task",level:"task"}){id}}"#,
        json!({"p":project}),
        "worktrackerIssuetypeCreateOne",
    ).await["id"].clone();
    let module = field(
        &left,
        "mutation($project:String!,$type:String!){create_work_item(project_id:$project,issue_type_id:$type,name:\"Workspace presence\"){id}}",
        json!({"project":project,"type":module_kind}),
        "create_work_item",
    ).await["id"].clone();
    let task = create_task(&left, project, &module, &task_kind, "Same branch").await;
    let t3_task = create_task(&left, project, &module, &task_kind, "T3 adoption").await;

    let right = BoardBackend::joined_from(&left, 2000).await;
    left.install_sync(&[&right]).await;
    for (board, name) in [(&left, "Left Mac"), (&right, "Right Mac")] {
        ticketry_settings::assign_board_person(
            board.database(),
            name,
            ticketry_settings::BoardPersonChoice::new_person(name),
        )
        .await
        .unwrap();
    }
    let a = create_checkout(
        &left,
        &module,
        &task,
        &fixture.path().join("left-repo"),
        "left",
    )
    .await;
    let b = create_checkout(
        &right,
        &module,
        &task,
        &fixture.path().join("right-repo"),
        "right",
    )
    .await;
    assert_eq!(a["branch"], b["branch"]);
    assert_ne!(a["path"], b["path"]);
    // Preserve the Git checkout while removing its index row, as after an
    // interrupted settlement or an external creation. The next normal
    // operation must adopt it without claiming who originally cut it.
    let removed = worktree::Entity::delete_many()
        .filter(worktree::Column::Path.eq(b["path"].as_str().unwrap()))
        .exec(right.database())
        .await
        .unwrap();
    assert_eq!(removed.rows_affected, 1);
    let adopted = index_checkout(&right, &task).await;
    assert_eq!(adopted, b);

    let checkout_a = Path::new(a["path"].as_str().unwrap());
    let checkout_b = Path::new(b["path"].as_str().unwrap());
    let head_a = git(checkout_a, &["rev-parse", "HEAD"]);
    let head_b = git(checkout_b, &["rev-parse", "HEAD"]);
    assert_ne!(head_a, head_b);

    let mut link = BoardLink::new();
    exchange(&left, &right, &mut link).await;
    for board in [&left, &right] {
        let rows = board.graphql(OBSERVED, json!({})).await;
        assert!(rows["errors"].is_null(), "{rows}");
        let trees = rows["data"]["boardWorktreePresence"]["nodes"]
            .as_array()
            .unwrap();
        assert_eq!(trees.len(), 2, "{rows}");
        for (owner, head, origin) in [
            (left.mac_id(), &head_a, "ticketry"),
            (right.mac_id(), &head_b, "unknown"),
        ] {
            let row = trees.iter().find(|row| row["boardMacId"] == owner).unwrap();
            assert_eq!(row["branch"], a["branch"]);
            assert_eq!(row["headCommit"], head.as_str());
            assert_eq!(row["origin"], origin);
        }
        let folders = rows["data"]["boardModuleFolderPresence"]["nodes"]
            .as_array()
            .unwrap();
        assert_eq!(folders.len(), 2);
        assert!(folders.iter().all(|row| row["available"] == true
            && row["repositoryAddress"] == "https://git.example/project/repo.git"));
        let wire = rows.to_string();
        for secret in [
            fixture.path().to_str().unwrap(),
            "fixture-password",
            "fixture-token",
        ] {
            assert!(!wire.contains(secret), "{wire}");
        }
    }

    git(
        checkout_a,
        &["commit", "-q", "--allow-empty", "-m", "advanced"],
    );
    let advanced = git(checkout_a, &["rev-parse", "HEAD"]);
    // Keep the folders present while Git cannot read their repository.
    let config = fixture.path().join("left-repo/.git/config");
    let original = std::fs::read(&config).unwrap();
    std::fs::write(&config, "[malformed").unwrap();
    exchange(&left, &right, &mut link).await;
    let rows = right.graphql(OBSERVED, json!({})).await;
    let trees = rows["data"]["boardWorktreePresence"]["nodes"]
        .as_array()
        .unwrap();
    assert!(trees.iter().any(|row| row["boardMacId"] == left.mac_id()
        && row["available"] == true
        && row["headCommit"] == head_a));
    let folders = rows["data"]["boardModuleFolderPresence"]["nodes"]
        .as_array()
        .unwrap();
    assert!(folders.iter().any(|row| row["boardMacId"] == left.mac_id()
        && row["available"] == true
        && row["repositoryAddress"] == "https://git.example/project/repo.git"));
    std::fs::write(&config, original).unwrap();

    exchange(&left, &right, &mut link).await;
    let rows = right.graphql(OBSERVED, json!({})).await;
    let trees = rows["data"]["boardWorktreePresence"]["nodes"]
        .as_array()
        .unwrap();
    assert!(trees
        .iter()
        .any(|row| row["boardMacId"] == left.mac_id() && row["headCommit"] == advanced));
    assert!(trees
        .iter()
        .any(|row| row["boardMacId"] == right.mac_id() && row["headCommit"] == head_b));

    let left_repository = fixture.path().join("left-repo");
    replicates_explicit_t3_adoption_and_unlink(
        &left,
        &right,
        &mut link,
        t3_task.as_str().unwrap(),
        &left_repository,
    )
    .await;

    git(&left_repository, &["remote", "remove", "origin"]);
    exchange(&left, &right, &mut link).await;
    let rows = right.graphql(OBSERVED, json!({})).await;
    let folders = rows["data"]["boardModuleFolderPresence"]["nodes"]
        .as_array()
        .unwrap();
    assert!(folders.iter().any(|row| row["boardMacId"] == left.mac_id()
        && row["available"] == true
        && row["repositoryAddress"].is_null()));
    assert!(folders.iter().any(|row| row["boardMacId"] == right.mac_id()
        && row["available"] == true
        && row["repositoryAddress"] == "https://git.example/project/repo.git"));

    // An out-of-band directory removal cannot keep advertising Git's stale
    // registration, and clearing a Module link does not alter the peer.
    std::fs::remove_dir_all(checkout_a).unwrap();
    field(
        &left,
        "mutation($module:String!){clear_module_link(module_id:$module)}",
        json!({"module":module}),
        "clear_module_link",
    )
    .await;
    exchange(&left, &right, &mut link).await;
    let rows = right.graphql(OBSERVED, json!({})).await;
    for (relation, identity, subject) in [
        ("boardWorktreePresence", "taskId", &task),
        ("boardModuleFolderPresence", "moduleId", &module),
    ] {
        let facts = rows["data"][relation]["nodes"].as_array().unwrap();
        assert!(facts.iter().any(|row| &row[identity] == subject
            && row["boardMacId"] == left.mac_id()
            && row["available"] == false));
        assert!(facts.iter().any(|row| &row[identity] == subject
            && row["boardMacId"] == right.mac_id()
            && row["available"] == true));
    }
}
