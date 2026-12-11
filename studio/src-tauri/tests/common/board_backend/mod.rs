//! A disposable board exposing the production GraphQL command and status surfaces.

mod join_quiescence;
mod link;
mod snapshot;
mod status;

#[allow(unused_imports)]
pub use join_quiescence::AppJoinQuiescence;
pub use link::BoardLink;

use std::path::Path;

use sea_orm::DatabaseConnection;
use serde_json::{json, Value};
use tauri_graphql::{TransportApi, TransportApiImpl};
use tempfile::TempDir;
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{
    adopt_worktracker_and_install, ComposedCommandRuntime, InstallationOwnership,
};

pub struct BoardBackend {
    running: Option<RunningBackend>,
    directory: TempDir,
    mac_id: String,
}

struct RunningBackend {
    transport: TransportApiImpl,
    runtime: ComposedCommandRuntime,
    _guard: DataDirectoryGuard,
}

impl BoardBackend {
    pub async fn start(initial_millis: i64) -> Self {
        let directory = tempfile::tempdir().expect("create a board data directory");
        Self::start_in(directory, initial_millis).await
    }

    /// Start a second backend from the same pre-capture test baseline.
    pub async fn joined_from(source: &Self, initial_millis: i64) -> Self {
        let directory = snapshot::snapshot_before_capture(source.database()).await;
        Self::start_in(directory, initial_millis).await
    }

    /// Enable capture after bootstrapping one owner and granting each copied
    /// backend its own slot. Product join delivers the same grant over its link.
    pub async fn install_sync(&self, peers: &[&Self]) {
        use ticketry_work_management::{
            accept_number_grant, claim_initial_number_reserves, grant_join_numbers,
        };
        claim_initial_number_reserves(self.database(), self.mac_id())
            .await
            .expect("claim the source board's original number ownership");
        for peer in peers {
            let grant = grant_join_numbers(self.database(), peer.mac_id(), peer.mac_id())
                .await
                .expect("reserve a distinct number slot for the joined board");
            accept_number_grant(peer.database(), peer.mac_id(), self.mac_id(), &grant)
                .await
                .expect("install the joined board's number authority");
        }
        for board in std::iter::once(self).chain(peers.iter().copied()) {
            ticketry_board_sync::install(board.database(), board.mac_id())
                .await
                .expect("install capture with number authority");
        }
        // A product join records every Board Mac. Record the declared
        // topology the same way, so journal retention waits for a declared
        // Mac that has not synced yet instead of releasing work it lacks.
        let boards: Vec<&Self> = std::iter::once(self).chain(peers.iter().copied()).collect();
        for board in &boards {
            for other in boards.iter().filter(|other| other.mac_id() != board.mac_id()) {
                use sea_orm::{ConnectionTrait, DbBackend, Statement};
                board
                    .database()
                    .execute_raw(Statement::from_sql_and_values(
                        DbBackend::Sqlite,
                        "INSERT INTO board_sync_peers(peer_id, received_through) VALUES (?, 0)
                         ON CONFLICT(peer_id) DO NOTHING",
                        [other.mac_id().into()],
                    ))
                    .await
                    .expect("record the declared board topology");
            }
        }
    }

    /// Set up a legacy database row that predates the GraphQL transport
    /// request-size limit. Subsequent edits still use the public API.
    #[allow(dead_code)]
    pub async fn seed_legacy_description(&self, issue_id: &str, description: &str) {
        use sea_orm::{ConnectionTrait, DbBackend, Statement};
        let updated = self
            .database()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE worktracker_issue SET description = ? WHERE id = ?",
                [description.into(), issue_id.replace('-', "").into()],
            ))
            .await
            .expect("seed legacy snapshot before enabling capture");
        assert_eq!(updated.rows_affected(), 1);
    }

    async fn start_in(directory: TempDir, initial_millis: i64) -> Self {
        let mac_id = uuid::Uuid::new_v4().to_string();
        let running = Self::boot(directory.path(), &mac_id).await;
        let board = Self {
            running: Some(running),
            directory,
            mac_id,
        };
        board.set_clock_millis(initial_millis).await;
        board
    }

    async fn boot(directory: &Path, mac_id: &str) -> RunningBackend {
        let guard = DataDirectoryGuard::acquire(directory).expect("own the board data directory");
        let transport = TransportApiImpl::new();
        let adopted = adopt_worktracker_and_install(
            &directory.join("rust-core.sqlite3"),
            directory,
            &transport,
            InstallationOwnership::Owned,
        )
        .await
        .expect("adopt the board and install the complete GraphQL endpoint");

        ticketry_board_sync::initialize_clock(adopted.runtime.commands(), mac_id)
            .await
            .expect("initialize the board clock");

        // Open the command gate as the development adapter does once its
        // store and schema startup has completed.
        ticketry_settings::publish_readiness(
            directory,
            &ticketry_settings::Slice2Readiness::complete(),
        )
        .expect("publish Settings readiness");
        ticketry_runs::publish_readiness(directory, &ticketry_runs::Slice3Readiness::complete())
            .expect("publish Runs readiness");
        ticketry_workspace_runtime::publish_readiness(
            directory,
            &ticketry_workspace_runtime::Slice4Readiness::complete(),
        )
        .expect("publish Workspace readiness");

        RunningBackend {
            transport,
            runtime: adopted.runtime,
            _guard: guard,
        }
    }

    fn running(&self) -> &RunningBackend {
        self.running.as_ref().expect("board backend is running")
    }

    pub fn data_directory(&self) -> &Path {
        self.directory.path()
    }

    pub fn mac_id(&self) -> &str {
        &self.mac_id
    }

    pub async fn set_clock_millis(&self, millis: i64) {
        ticketry_board_sync::set_wall_clock_override(self.database(), Some(millis))
            .await
            .expect("set this board's clock");
    }

    pub async fn clock_millis(&self) -> i64 {
        ticketry_board_sync::read_wall_clock(self.database())
            .await
            .expect("read this board's clock")
    }

    /// The existing command pool for wiring a backend capability under test.
    pub fn database(&self) -> &DatabaseConnection {
        self.running().runtime.commands()
    }

    /// The workspace commands used by the production desktop and Board runtime.
    #[allow(dead_code)]
    pub fn worktree_operations(&self) -> &ticketry_workspace_runtime::WorktreeOperations {
        self.running()
            .runtime
            .worktree_operations()
            .expect("compose Worktree operations for the board backend")
    }

    #[allow(dead_code)]
    pub fn board_workflow_slot(&self) -> ticketry_work_management::BoardWorkflowSlot {
        self.running().runtime.board_workflow_slot()
    }

    #[allow(dead_code)]
    pub async fn start_mcp_with_board_workflow(&self) -> ticketry_mcp::McpRuntime {
        let running = self.running();
        ticketry_mcp::McpRuntime::start_with_board_workflow(
            ticketry_mcp::McpConfiguration {
                database_path: self.data_directory().join("state.db"),
                media_root: self.data_directory().join("media"),
            },
            &running._guard,
            running.runtime.terminal_launch_service(),
            None,
            running.runtime.board_workflow_slot(),
        )
        .await
        .expect("start the disposable Board MCP listener")
    }

    pub fn events(&self) -> ticketry_runs::StatusEventRepository {
        ticketry_runs::RunsServices::new(self.database().clone())
            .outbox()
            .events()
            .clone()
    }

    pub async fn restart(&mut self) {
        let RunningBackend {
            transport,
            runtime,
            _guard,
        } = self
            .running
            .take()
            .expect("stop the previous board backend");
        drop(transport);
        runtime
            .commands()
            .close_by_ref()
            .await
            .expect("close the previous command pool");
        drop(runtime);
        drop(_guard);
        self.running = Some(Self::boot(self.directory.path(), &self.mac_id).await);
    }

    /// Execute a public operation and return its GraphQL response envelope.
    pub async fn graphql(&self, query: &str, variables: Value) -> Value {
        let request = json!({ "query": query, "variables": variables }).to_string();
        let response = self
            .running()
            .transport
            .clone()
            .graphql_execute(request)
            .await;
        serde_json::from_str(&response).expect("decode the public GraphQL response")
    }

    pub fn status(&self, project_id: &str, after_cursor: Option<i64>) -> status::StatusFeed<'_> {
        status::StatusFeed::new(&self.running().transport, project_id, after_cursor)
    }
}
