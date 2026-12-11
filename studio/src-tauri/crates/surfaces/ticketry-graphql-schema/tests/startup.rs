#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use sea_orm::{ConnectOptions, ConnectionTrait, Database};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_tool_discovery::{approve_executable_path, SupportedTool};

/// The title queries read two rows and never touch the app-server, so they
/// answer well inside this; one that waited on the Codex reader would not.
const TITLE_QUERY_BUDGET: Duration = Duration::from_secs(1);
/// The client's initialize timeout (`RESPONSE_TIMEOUT` in
/// `ticketry-codex-app-server`). It kills the app-server when this runs out.
const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long foundation startup may run on after the background title reader
/// spawns the app-server. Startup normally returns before that spawn, so this
/// excludes migrations and leaves wide headroom. A startup that waited on
/// initialize under a shorter bound of its own overruns it only if that bound
/// is this long or longer; a wait until the initialize timeout always does.
const PAST_SPAWN_BUDGET: Duration = Duration::from_secs(2);
/// Turns a deadlock into a failure. It is not what these tests measure, so a
/// loaded machine running migrations slowly does not fail them.
const HANG_GUARD: Duration = Duration::from_secs(60);

/// Both tests adopt an installation, and adoption starts the title reader from
/// the approved Codex under the process-wide data directory. Run them one at a
/// time so one test's override never launches or times the other's app-server.
static STARTUP_ENVIRONMENT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct DataDirectoryOverride(Option<std::ffi::OsString>);

impl DataDirectoryOverride {
    fn set(path: &Path) -> Self {
        let previous = std::env::var_os("TICKETRY_DATA_DIR");
        std::env::set_var("TICKETRY_DATA_DIR", path);
        Self(previous)
    }
}

impl Drop for DataDirectoryOverride {
    fn drop(&mut self) {
        match self.0.take() {
            Some(value) => std::env::set_var("TICKETRY_DATA_DIR", value),
            None => std::env::remove_var("TICKETRY_DATA_DIR"),
        }
    }
}

/// A Codex app-server that reads initialize and never answers it. Every
/// spawn appends its process id to one list (a single small append, so a line
/// is never seen half-written) and records the request once read (written
/// aside and renamed, so it appears complete or not at all).
struct HangingAppServer {
    directory: PathBuf,
}

impl HangingAppServer {
    fn install(data_directory: &Path) -> (Self, PathBuf) {
        let executable = data_directory.join("codex");
        fs::write(
            &executable,
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf 'codex 1.0.0\\n'; exit 0; fi\nhere=\"${0%/*}\"\nprintf '%s\\n' \"$$\" >> \"$here/app-server-pids\"\nIFS= read -r request\nprintf '%s' \"$request\" > \"$here/app-server-started.partial\"\nmv \"$here/app-server-started.partial\" \"$here/app-server-started\"\nwhile IFS= read -r request; do :; done\n",
        )
        .expect("write hanging app-server");
        let mut permissions = fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&executable, permissions).unwrap();
        let server = Self {
            directory: data_directory.to_path_buf(),
        };
        (server, executable)
    }

    /// The request an app-server read, once one has read it.
    fn received(&self) -> Option<String> {
        fs::read_to_string(self.directory.join("app-server-started")).ok()
    }

    /// The process id of every app-server spawned so far.
    fn spawned(&self) -> Vec<String> {
        fs::read_to_string(self.directory.join("app-server-pids"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// How long ago the app-server was spawned, once one has been. Only one
    /// is ever spawned, and its spawn is the list's only write.
    fn since_spawn(&self) -> Option<Duration> {
        let spawned = fs::metadata(self.directory.join("app-server-pids"))
            .and_then(|metadata| metadata.modified())
            .ok()?;
        Some(
            SystemTime::now()
                .duration_since(spawned)
                .unwrap_or_default(),
        )
    }

    /// Where the initialize of the app-servers spawned so far stands. The
    /// client kills an app-server as soon as its initialize times out
    /// (`INITIALIZE_TIMEOUT`), before any caller awaiting it resumes, so this
    /// is `Resolved` from the moment a caller could have waited one out.
    fn initialize(&self) -> Initialize {
        let spawned = self.spawned();
        if spawned.is_empty() {
            return Initialize::NotSpawned;
        }
        let alive = spawned.iter().all(|process_id| {
            let status = std::process::Command::new("ps")
                .args(["-o", "stat=", "-p", process_id])
                .output()
                .expect("ps observes the app-server process");
            let state = String::from_utf8_lossy(&status.stdout);
            let state = state.trim();
            // A killed child not yet reaped is a zombie: no longer waiting.
            status.status.success() && !state.is_empty() && !state.starts_with('Z')
        });
        if alive {
            Initialize::Pending
        } else {
            Initialize::Resolved
        }
    }
}

#[derive(Debug, PartialEq)]
enum Initialize {
    /// No app-server has been spawned yet.
    NotSpawned,
    /// Every app-server spawned is still waiting on its unanswered initialize.
    Pending,
    /// An initialize timed out and the client killed its app-server.
    Resolved,
}

async fn seed_safe_title(database_path: &Path) {
    let mut options = ConnectOptions::new(format!("sqlite:{}?mode=rw", database_path.display()));
    options.max_connections(1);
    let database = Database::connect(options).await.unwrap();
    database
        .execute_unprepared("PRAGMA foreign_keys = OFF")
        .await
        .unwrap();
    database
        .execute_unprepared(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, ended_at, provider_session_id, scope, launch_unattended) VALUES
             ('run-safe', 'scratch', 'codex', 'running', '2026-08-30T10:00:00Z', NULL, 'thread-safe', 'instant', 0);
             INSERT INTO terminal_launch_material (effect_id, agent_run_id, schema_version, request_id, issue_id, project_id, module_id, task_id, provider, scope, prompt, required_skills, working_directory_identity, initial_columns, initial_rows, created_at) VALUES
             ('effect-safe', 'run-safe', 1, 'request-safe', 'scratch', 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 'scratch', 'codex', 'instant', 'Context\n\nUser''s request:\n  Keep the safe title\n\nYour job:\n  hidden', '[]', '/private/repo', 80, 24, '2026-08-30T10:00:00Z');",
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn startup_applies_new_migrations_to_an_owned_installation() {
    let _environment = STARTUP_ENVIRONMENT.lock().await;
    let directory = tempfile::tempdir().unwrap();
    ticketry_installation::provision(directory.path())
        .await
        .unwrap();
    ticketry_work_management::ensure_adopted(directory.path())
        .await
        .unwrap();
    ticketry_runs::ensure_adopted(directory.path())
        .await
        .unwrap();
    ticketry_terminal::ensure_terminal_persistence_adopted(directory.path())
        .await
        .unwrap();
    ticketry_agent_execution::ensure_adopted(directory.path())
        .await
        .unwrap();
    let database_path = directory.path().join("state.db");
    let database = Database::connect(format!("sqlite:{}?mode=rw", database_path.display()))
        .await
        .unwrap();
    database
        .execute_unprepared(
            "DROP TABLE ticketry_launch_binding_profile_migration;
             ALTER TABLE worktracker_launchbinding DROP COLUMN profile;
             ALTER TABLE terminal_launch_material DROP COLUMN profile;
             DELETE FROM worktracker_agentmodel WHERE name='glm-5.3-flash';
             DROP TABLE ticketry_codex_glm_5_3_flash_catalog_migration;",
        )
        .await
        .unwrap();
    database.close().await.unwrap();

    let api = TransportApiImpl::new();
    let adopted = adopt_worktracker_and_install(
        &directory.path().join("rust-core.sqlite3"),
        directory.path(),
        &api,
        InstallationOwnership::Owned,
    )
    .await
    .expect("reopen the prior owned schema");
    let database = adopted.runtime.commands();
    for table in ["worktracker_launchbinding", "terminal_launch_material"] {
        let columns = database
            .query_all_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Sqlite,
                format!("PRAGMA table_info('{table}')"),
            ))
            .await
            .unwrap();
        assert!(columns
            .iter()
            .any(|row| row.try_get::<String>("", "name").as_deref() == Ok("profile")));
    }
    let model_count = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM worktracker_agentmodel WHERE name='glm-5.3-flash'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(model_count, 1);
}

#[tokio::test]
async fn hung_codex_initialize_does_not_delay_foundation_or_replace_the_safe_title() {
    let _environment = STARTUP_ENVIRONMENT.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let (app_server, executable) = HangingAppServer::install(directory.path());
    let _data_directory = DataDirectoryOverride::set(directory.path());
    approve_executable_path(SupportedTool::Codex, executable).unwrap();
    let api = TransportApiImpl::new();

    let _adopted = tokio::time::timeout(
        HANG_GUARD,
        adopt_worktracker_and_install(
            &directory.path().join("rust-core.sqlite3"),
            directory.path(),
            &api,
            InstallationOwnership::Owned,
        ),
    )
    .await
    .expect("foundation startup must finish")
    .expect("install foundation");
    let past_spawn = app_server.since_spawn();
    // Judged by the initialize's own state, not a budget on all of startup,
    // so slow migrations on a loaded machine cannot fail it: a startup that
    // awaited the hung initialize resumes only after the client gave up and
    // killed the app-server. One that did not returns before the app-server
    // was spawned, or while its initialize is still unanswered.
    assert_ne!(
        app_server.initialize(),
        Initialize::Resolved,
        "foundation startup returned {past_spawn:?} after the app-server spawned, after its \
         initialize had timed out ({INITIALIZE_TIMEOUT:?}): startup either waited on Codex \
         initialize, or ran past the timeout after the spawn"
    );
    assert!(
        past_spawn.unwrap_or_default() < PAST_SPAWN_BUDGET,
        "foundation startup returned {past_spawn:?} after the app-server spawned, though it \
         normally returns before the spawn: startup either waited on Codex initialize, or this \
         machine ran it over {PAST_SPAWN_BUDGET:?} past the spawn"
    );
    seed_safe_title(&directory.path().join("state.db")).await;

    tokio::time::timeout(HANG_GUARD, async {
        while app_server.received().is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("background title reader must launch the approved app-server");
    assert!(
        app_server
            .received()
            .unwrap()
            .contains(r#""method":"initialize""#),
        "background app-server must receive initialize"
    );
    assert_eq!(
        app_server.initialize(),
        Initialize::Pending,
        "the hung initialize timed out before the title query was asked, so this run cannot show the query ignores it"
    );

    let request = serde_json::json!({
        "query": "query { tickets: instant_run_tickets(project_id: \"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa\", module_id: \"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb\") { title } providerTitle: instant_run_ticket_title(agent_run_id: \"run-safe\") }"
    });
    let asked = Instant::now();
    let encoded =
        tokio::time::timeout(HANG_GUARD, api.clone().graphql_execute(request.to_string()))
            .await
            .expect("title queries must finish");
    let answered_after = asked.elapsed();
    // Joining the pending initialize would outlive it; starting another would
    // spawn a second app-server; waiting on the reader slot would be slow.
    assert_eq!(
        app_server.initialize(),
        Initialize::Pending,
        "title queries must not wait for the pending Codex initialize"
    );
    assert_eq!(
        app_server.spawned().len(),
        1,
        "title queries must reuse the one resident app-server"
    );
    assert!(
        answered_after < TITLE_QUERY_BUDGET,
        "title queries must not wait on the Codex reader: answered after {answered_after:?}"
    );
    let response: serde_json::Value = serde_json::from_str(&encoded).unwrap();

    assert_eq!(response["errors"], serde_json::Value::Null);
    assert_eq!(
        response["data"],
        serde_json::json!({
            "tickets": [{"title": "Keep the safe title"}],
            "providerTitle": null
        })
    );
}
