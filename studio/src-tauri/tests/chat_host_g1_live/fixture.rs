//! The G1 instance's data: the historical execution fixture, a real git
//! repository with one worktree per ticket, a workflow with one agent edge
//! and one human-only edge, Claude's cheapest model in the catalog, and a
//! project named by a random token for F7's positive control.

use std::path::{Path, PathBuf};
use std::process::Command;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

use crate::common::execution_legacy_fixture::{MODULE, PROJECT};

pub const ISSUE_TYPE: &str = "00000000000000000000000000089304";
pub const TODO: &str = "00000000000000000000000000089302";
pub const IN_PROGRESS: &str = "00000000000000000000000000089350";
pub const DONE: &str = "00000000000000000000000000089351";
pub const CLAUDE_MODEL: &str = "claude-haiku-5-5";

/// A ticket the harness can launch: its Work Item, key and worktree.
#[derive(Clone, Debug)]
pub struct Ticket {
    pub task_id: &'static str,
    pub key: &'static str,
    pub seq: i64,
}

pub const TICKETS: [Ticket; 3] = [
    Ticket {
        task_id: "00000000000000000000000000089307",
        key: "T893-893",
        seq: 893,
    },
    Ticket {
        task_id: "00000000000000000000000000089310",
        key: "T893-895",
        seq: 895,
    },
    Ticket {
        task_id: "00000000000000000000000000089309",
        key: "T893-894",
        seq: 894,
    },
];

/// The folders the fixture made; dropped with the harness.
pub struct Checkout {
    _root: tempfile::TempDir,
    pub repository: PathBuf,
}

impl Checkout {
    pub fn worktree(&self, ticket: &Ticket) -> PathBuf {
        self.repository
            .parent()
            .expect("the repository has a parent")
            .join(format!("wt-{}", ticket.seq))
    }
}

fn git(folder: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .current_dir(folder)
        .args(["-c", "user.name=G1", "-c", "user.email=g1@example.invalid"])
        .args(arguments)
        .status()
        .expect("run git");
    assert!(status.success(), "git {arguments:?} failed");
}

/// A repository with one commit and a worktree on `ticketry-<seq>` per
/// ticket, every path resolved (macOS temp folders sit behind a symlink).
pub fn checkout() -> Checkout {
    let root = tempfile::tempdir().expect("create the G1 checkout folder");
    let base = root
        .path()
        .canonicalize()
        .expect("resolve the checkout folder");
    let repository = base.join("repo");
    std::fs::create_dir_all(&repository).unwrap();
    git(&repository, &["init", "-q", "-b", "main"]);
    std::fs::write(repository.join("README.md"), "G1 scratch repository\n").unwrap();
    git(&repository, &["add", "README.md"]);
    git(&repository, &["commit", "-q", "-m", "init"]);
    let checkout = Checkout {
        _root: root,
        repository,
    };
    for ticket in &TICKETS {
        let folder = checkout.worktree(ticket);
        git(
            &checkout.repository,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &format!("ticketry-{}", ticket.seq),
                folder.to_str().unwrap(),
            ],
        );
    }
    checkout
}

async fn run(database: &DatabaseConnection, sql: &str, values: Vec<sea_orm::Value>) {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            sql,
            values,
        ))
        .await
        .unwrap_or_else(|error| panic!("seed the G1 instance: {error}\n{sql}"));
}

/// Seeds the composed instance. Returns the token project's name.
pub async fn seed(database: &DatabaseConnection, checkout: &Checkout) -> String {
    let stamp = "2026-12-08 09:00:00";
    run(
        database,
        "INSERT INTO worktracker_state
         (id, name, \"group\", color, created_at, updated_at, project_id, sort_order, is_protected)
         VALUES (?, 'In Progress', 'started', '#F1C21B', ?, ?, ?, 2, 0),
                (?, 'Done', 'completed', '#24A148', ?, ?, ?, 3, 0)",
        vec![
            IN_PROGRESS.into(),
            stamp.into(),
            stamp.into(),
            PROJECT.into(),
            DONE.into(),
            stamp.into(),
            stamp.into(),
            PROJECT.into(),
        ],
    )
    .await;
    run(
        database,
        "INSERT INTO worktracker_issuetypetransition
         (issue_type_id, from_state_id, to_state_id, agent_allowed, handoff)
         VALUES (?, ?, ?, 1, 0), (?, ?, ?, 0, 0)",
        vec![
            ISSUE_TYPE.into(),
            TODO.into(),
            IN_PROGRESS.into(),
            ISSUE_TYPE.into(),
            IN_PROGRESS.into(),
            DONE.into(),
        ],
    )
    .await;
    run(
        database,
        "INSERT INTO worktracker_agentmodel (id, name, provider_id)
         VALUES ('00000000000000000000000000089372', ?, '00000000000000000000000000089381')",
        vec![CLAUDE_MODEL.into()],
    )
    .await;
    let token = format!("g1tok{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    run(
        database,
        "INSERT INTO worktracker_project
         (id, name, slug, description, seq_counter, created_at, updated_at, state_revision,
          onboarding_required)
         VALUES ('00000000000000000000000000089399', ?, 'G1T', '', 0, ?, ?, 0, 0)",
        vec![token.clone().into(), stamp.into(), stamp.into()],
    )
    .await;
    let repository = checkout.repository.display().to_string();
    for ticket in &TICKETS {
        let folder = checkout.worktree(ticket).display().to_string();
        let branch = format!("ticketry-{}", ticket.seq);
        run(
            database,
            "DELETE FROM worktrees WHERE task_id = ?",
            vec![ticket.task_id.into()],
        )
        .await;
        run(
            database,
            "INSERT INTO worktrees
             (id, task_id, workspace_slug, project_id, module_id, ticket_seq, repo_root, path,
              branch, base_branch, base_commit, status, ephemeral, created_at, updated_at)
             VALUES (?, ?, 'execution-adoption', ?, ?, ?, ?, ?, ?, 'main', '0123456789abcdef',
                     'active', 0, ?, ?)",
            vec![
                format!("worktree-g1-{}", ticket.seq).into(),
                ticket.task_id.into(),
                PROJECT.into(),
                MODULE.into(),
                ticket.seq.into(),
                repository.clone().into(),
                folder.into(),
                branch.into(),
                stamp.into(),
                stamp.into(),
            ],
        )
        .await;
    }
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(MODULE, &repository)
        .await
        .expect("link the module to the repository root");
    token
}

/// The run's workflow state name, read back for F4.
pub async fn state_name(database: &DatabaseConnection, task_id: &str) -> Option<String> {
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT s.name FROM worktracker_issue i JOIN worktracker_state s ON s.id = i.state_id
             WHERE i.id = ?",
            [task_id.into()],
        ))
        .await
        .ok()
        .flatten()
        .and_then(|row| row.try_get_by_index(0).ok())
}
