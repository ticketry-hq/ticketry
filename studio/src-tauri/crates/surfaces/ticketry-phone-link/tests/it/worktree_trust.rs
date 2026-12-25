//! Trusting a new worktree from a phone, on a real Ticketry board. Every agent
//! keeps its trust in the person's home folder, so the test that writes any
//! runs as a process of its own with a disposable home.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};
use ticketry_launch::{
    CreateTerminalSession, InteractiveLaunchAuthority, LaunchAuthorityService, TerminalLaunchKind,
};

use super::real_board::{field, module, ticket, Module, RealBoard};

const CREATE: &str =
    "mutation($t:String!,$o:String!){worktree_create(task_id:$t,operation_id:$o){path}}";
const HOME: &str = "TICKETRY_TEST_TRUST_HOME";

#[test]
fn a_new_worktree_is_trusted_for_every_agent_that_is_turned_on() {
    let home = tempfile::tempdir().unwrap();
    let tools = home.path().join(".local/bin");
    std::fs::create_dir_all(&tools).unwrap();
    let claude = tools.join("claude");
    std::fs::write(&claude, "#!/bin/sh\necho '2.1.300 (Claude Code)'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "worktree_trust::trust_in_a_disposable_home",
            "--ignored",
            "--nocapture",
        ])
        .env(HOME, home.path())
        .env("HOME", home.path())
        .env("CODEX_HOME", home.path().join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude"))
        .env("MUXED_WORKTREES_DIR", home.path().join("worktrees"))
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}

#[tokio::test]
#[ignore = "run by the test above, which gives it a disposable home"]
async fn trust_in_a_disposable_home() {
    let Some(home) = std::env::var_os(HOME) else {
        return;
    };
    assert_eq!(std::env::var_os("HOME").as_ref(), Some(&home));
    let home = Path::new(&home);
    std::fs::create_dir_all(home.join("codex")).unwrap();
    std::fs::create_dir_all(home.join("claude")).unwrap();
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let module = module(&phone, board.folder.path()).await;
    let ticket = ticket(&phone, &module).await;
    let route = format!("/worktrees/{ticket}/trust");
    let created = json!({ "t": ticket, "o": uuid::Uuid::new_v4().to_string() });
    let worktree = field(&phone, "worktree_create", CREATE, created).await;
    let folder = worktree["path"].as_str().unwrap();

    let authority = LaunchAuthorityService::new(board.database().clone());
    let start = |provider| task_launch(&module, &ticket, provider);
    for provider in ["codex", "claude"] {
        let refused = authority.resolve(&start(provider)).await.unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("worktree_trust_approval_required"),
            "{refused}"
        );
    }

    assert_eq!(
        phone.post(&route, json!({})).await,
        (200, json!({ "untrusted": [] }))
    );
    for provider in ["codex", "claude"] {
        authority.resolve(&start(provider)).await.unwrap();
    }
    // Only this folder, and asking again changes nothing.
    let codex = home.join("codex/config.toml");
    let trusted = std::fs::read_to_string(&codex).unwrap();
    assert_eq!(trusted.matches("trust_level").count(), 1, "{trusted}");
    assert_eq!(
        phone.post(&route, json!({})).await,
        (200, json!({ "untrusted": [] }))
    );
    assert_eq!(std::fs::read_to_string(&codex).unwrap(), trusted);

    // The person's own no stays, and the other agent is trusted all the same.
    let folder = Path::new(folder).canonicalize().unwrap();
    std::fs::write(&codex, trusted.replace("\"trusted\"", "\"untrusted\"")).unwrap();
    let state = home.join("claude/.claude.json");
    std::fs::write(&state, "{}").unwrap();
    let (status, answer) = phone.post(&route, json!({})).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["untrusted"].as_array().unwrap().len(), 1, "{answer}");
    assert_eq!(answer["untrusted"][0]["provider"], "codex");
    assert_eq!(answer["untrusted"][0]["denied"], true);
    assert!(std::fs::read_to_string(&codex)
        .unwrap()
        .contains("\"untrusted\""));
    let state: Value = serde_json::from_str(&std::fs::read_to_string(&state).unwrap()).unwrap();
    assert_eq!(
        state["projects"][folder.to_str().unwrap()]["hasTrustDialogAccepted"],
        true,
        "{state}"
    );

    // Settings that cannot be read are said, not written over.
    std::fs::write(&codex, "not = = toml").unwrap();
    let (_, answer) = phone.post(&route, json!({})).await;
    assert_eq!(answer["untrusted"][0]["denied"], false, "{answer}");
    assert_ne!(answer["untrusted"][0]["message"], "", "{answer}");
    assert_eq!(std::fs::read_to_string(&codex).unwrap(), "not = = toml");
}

#[tokio::test]
async fn there_is_nothing_to_trust_without_a_worktree() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let ticket = ticket(&phone, &module(&phone, board.folder.path()).await).await;
    let (status, refused) = phone
        .post(&format!("/worktrees/{ticket}/trust"), json!({}))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (422, &json!("worktree_not_found"))
    );
    let (status, refused) = phone
        .post("/worktrees/no-such-ticket/trust", json!({}))
        .await;
    assert_eq!(status, 422, "{refused}");
    assert_ne!(refused["code"], "worktree_not_found", "{refused}");
    let unsigned = board
        .link
        .call(reqwest::Method::POST, &format!("/worktrees/{ticket}/trust"))
        .send()
        .await
        .unwrap();
    assert_eq!(unsigned.status(), 401);
}

fn task_launch(module: &Module, ticket: &str, provider: &str) -> CreateTerminalSession {
    CreateTerminalSession {
        chat_environment_id: None,
        client_request_id: "launch-request".to_owned(),
        project_id: module.project.clone(),
        issue_id: ticket.to_owned(),
        module_id: module.id.clone(),
        target_id: ticket.to_owned(),
        kind: TerminalLaunchKind::Task,
        provider: Some(provider.to_owned()),
        profile: None,
        model: None,
        reasoning: None,
        policy_reference: None,
        prompt: None,
        resume_from_agent_run_id: None,
        automation_attempt_id: None,
        required_skills: Vec::new(),
        stage_skills: Vec::new(),
        working_directory_identity: format!("task:{ticket}"),
        design_directory_identity: None,
        document_relative_path: None,
        host: None,
        columns: 120,
        rows: 40,
    }
}
