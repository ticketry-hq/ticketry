//! Git actions whose caller hangs up: the Mac finishes them, and asking again
//! with the same operation id does nothing twice. A slow hook in the
//! disposable repository keeps each one busy past the phone's patience.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};

use super::link_fixture::Phone;
use super::real_board::{field, module, ticket, RealBoard};

const CREATE: &str = "mutation WorktreeCreate($t:String!,$o:String!){worktree_create(task_id:$t,operation_id:$o){kind branch path}}";
const PUSH: &str = "mutation WorktreePush($t:String!,$o:String!){worktree_push(task_id:$t,operation_id:$o){unpushed_count}}";
const PREVIEW: &str = "query($t:String!){worktree_merge_preview(task_id:$t){ready reason destination_branch confirmation_token}}";
const MERGE: &str = "mutation WorktreeMerge($t:String!,$o:String!,$d:String!,$c:String!){worktree_merge(task_id:$t,operation_id:$o,destination_branch:$d,confirmation_token:$c){outcome}}";

struct Repository {
    folder: PathBuf,
}

impl Repository {
    fn git(&self, arguments: &[&str]) -> String {
        git(&self.folder, arguments)
    }

    /// Runs whenever Git gets there: leaves a mark, then takes its time.
    fn slow_hook(&self, name: &str) -> PathBuf {
        let hooks = self.folder.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let marks = self.folder.join(".git").join(format!("{name}.marks"));
        let hook = hooks.join(name);
        std::fs::write(
            &hook,
            format!("#!/bin/sh\necho ran >> '{}'\nsleep 1\n", marks.display()),
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        marks
    }
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let done = Command::new("git")
        .current_dir(folder)
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    String::from_utf8(done.stdout).unwrap().trim().to_owned()
}

fn commit_file(folder: &Path, name: &str) {
    std::fs::write(folder.join(name), name).unwrap();
    git(folder, &["add", name]);
    git(folder, &["commit", "-q", "-m", name]);
}

fn times_run(marks: &Path) -> usize {
    std::fs::read_to_string(marks).map_or(0, |text| text.lines().count())
}

/// Sends a write and hangs up as soon as Git is busy with it.
async fn hang_up_during(phone: &Phone<'_>, query: &str, variables: &Value, marks: &Path) {
    let request = phone
        .link
        .call(Method::POST, "/graphql")
        .bearer_auth(&phone.token)
        .json(&json!({ "query": query, "variables": variables }))
        .send();
    tokio::select! {
        answer = request => panic!("answered before the hook: {answer:?}"),
        () = until(|| times_run(marks) > 0) => {}
    }
}

async fn until(happened: impl Fn() -> bool) {
    for _ in 0..200 {
        if happened() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("it never happened");
}

/// A linked repository and a ticket in it.
async fn repository(phone: &Phone<'_>, board: &RealBoard) -> (Repository, String) {
    let sample = module(phone, board.folder.path()).await;
    let ticket = ticket(phone, &sample).await;
    let repository = Repository {
        folder: board.folder.path().to_owned(),
    };
    repository.git(&["config", "user.name", "Test"]);
    repository.git(&["config", "user.email", "test@example.invalid"]);
    (repository, ticket)
}

#[tokio::test]
async fn an_abandoned_worktree_creation_finishes_once() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let (repository, ticket) = repository(&phone, &board).await;
    let marks = repository.slow_hook("post-checkout");
    let asked = json!({ "t": ticket, "o": uuid::Uuid::new_v4().to_string() });

    hang_up_during(&phone, CREATE, &asked, &marks).await;
    let checkouts = || {
        repository
            .git(&["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count()
    };
    until(|| checkouts() == 2).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;

    let again = field(&phone, "worktree_create", CREATE, asked).await;
    assert_eq!(again["kind"], "worktree");
    assert_eq!(checkouts(), 2);
    assert_eq!(times_run(&marks), 1);
}

#[tokio::test]
async fn an_abandoned_merge_finishes_and_a_repeat_moves_nothing() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let (repository, ticket) = repository(&phone, &board).await;
    let created = json!({ "t": ticket, "o": uuid::Uuid::new_v4().to_string() });
    let worktree = field(&phone, "worktree_create", CREATE, created).await;
    commit_file(Path::new(worktree["path"].as_str().unwrap()), "theirs.txt");
    commit_file(&repository.folder, "ours.txt");
    let before = repository.git(&["rev-parse", "main"]);
    let marks = repository.slow_hook("pre-merge-commit");

    let preview = field(
        &phone,
        "worktree_merge_preview",
        PREVIEW,
        json!({ "t": ticket }),
    )
    .await;
    assert_eq!(preview["ready"], true, "{preview}");
    let asked = json!({
        "t": ticket,
        "o": uuid::Uuid::new_v4().to_string(),
        "d": preview["destination_branch"],
        "c": preview["confirmation_token"],
    });
    hang_up_during(&phone, MERGE, &asked, &marks).await;
    assert_eq!(repository.git(&["rev-parse", "main"]), before);
    until(|| repository.git(&["rev-parse", "main"]) != before).await;
    let merged = repository.git(&["rev-parse", "main"]);
    assert_eq!(repository.git(&["rev-parse", "main^1"]), before);

    // Until the first one has written down how it went, the Mac refuses a repeat.
    let written = tokio::time::Instant::now() + Duration::from_secs(20);
    let again = loop {
        let answer = phone.graphql(MERGE, asked.clone()).await;
        if answer["errors"].is_null() {
            break answer["data"]["worktree_merge"].clone();
        }
        let held = answer["errors"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("leased by another worker"));
        assert!(held && tokio::time::Instant::now() < written, "{answer}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(again["outcome"], "merged");
    assert_eq!(repository.git(&["rev-parse", "main"]), merged);
    assert_eq!(times_run(&marks), 1);
}

#[tokio::test]
async fn an_abandoned_push_finishes_and_a_repeat_sends_nothing() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let (repository, ticket) = repository(&phone, &board).await;
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let address = remote.path().to_str().unwrap();
    repository.git(&["remote", "add", "origin", address]);
    repository.git(&["push", "-q", "-u", "origin", "main"]);
    let created = json!({ "t": ticket, "o": uuid::Uuid::new_v4().to_string() });
    let worktree = field(&phone, "worktree_create", CREATE, created).await;
    let checkout = Path::new(worktree["path"].as_str().unwrap());
    commit_file(checkout, "theirs.txt");
    let marks = repository.slow_hook("pre-push");
    let asked = json!({ "t": ticket, "o": uuid::Uuid::new_v4().to_string() });

    hang_up_during(&phone, PUSH, &asked, &marks).await;
    let pushed = format!("refs/heads/{}", worktree["branch"].as_str().unwrap());
    let on_remote = || {
        git(
            remote.path(),
            &["for-each-ref", "--format=%(objectname)", &pushed],
        )
    };
    until(|| !on_remote().is_empty()).await;
    assert_eq!(on_remote(), git(checkout, &["rev-parse", "HEAD"]));

    // The Mac keeps no record of a push; Git itself has nothing left to send.
    let again = phone.graphql(PUSH, asked).await;
    assert_eq!(
        again["errors"][0]["extensions"]["code"], "worktree_push_no_commits",
        "{again}"
    );
    assert_eq!(times_run(&marks), 1);
}
