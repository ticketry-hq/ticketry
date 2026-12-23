//! The campaign `execute_dependency_graph` arms in each edition (CODING-2859).
//!
//! Pocock runs a dependency graph as a serial campaign; editions that grant
//! parallel subtree runs keep the parallel default. The press goes over the
//! composed runtime's real MCP socket, so registry, dispatch and the Graph Run
//! service are the shipped ones.

use crate::common;

use common::execution_fixture as fixture;
use common::execution_harness::{public_id, ExecutionHarness};
use common::execution_placement_fixture::git;
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_edition::{has, EditionCapability};

#[tokio::test]
async fn execute_dependency_graph_arms_serial_unless_the_edition_runs_subtrees_in_parallel() {
    let mut harness = ExecutionHarness::start().await;
    let repository = harness.data_directory().join("module-checkout");
    let base_commit = git(&repository, &["rev-parse", "HEAD"]);
    let executed = harness.execute(fixture::PARALLEL_CAMPAIGN_ROOT).await;

    let parallel = has(EditionCapability::ParallelSubtreeRuns);
    let launched: Vec<&str> = executed["launched"]
        .as_array()
        .unwrap_or_else(|| panic!("press failed: {executed}"))
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect();
    let first = public_id(fixture::READY_FIRST);
    let second = public_id(fixture::READY_SECOND);
    if parallel {
        assert_eq!(launched, [first.as_str(), second.as_str()], "{executed}");
    } else {
        // A serial campaign starts only its first ready child.
        assert_eq!(launched, [first.as_str()], "{executed}");
    }

    let database = harness.database().await;
    let mode = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!(
                "SELECT execution_mode FROM graph_runs WHERE root_id = '{}'",
                fixture::PARALLEL_CAMPAIGN_ROOT
            ),
        ))
        .await
        .unwrap()
        .expect("the press armed a Graph Run")
        .try_get::<String>("", "execution_mode")
        .unwrap();
    assert_eq!(mode, if parallel { "parallel" } else { "serial" });
    let count = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM worktrees".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap();
    assert_eq!(count, if parallel { 2 } else { 0 });
    let status = ticketry_workspace_runtime::WorktreeStatusService::new(database.clone());
    for (child, name) in [
        (fixture::READY_FIRST, "CODIN-902-ready-first"),
        (fixture::READY_SECOND, "CODIN-903-ready-second"),
    ] {
        if parallel {
            let view = status.status(child).await.unwrap();
            let expected = harness
                .data_directory()
                .join("run-checkouts/module-checkout")
                .join(name);
            assert_eq!(view.branch.as_deref(), Some(format!("wt/{name}").as_str()));
            assert_eq!(view.path.as_deref(), expected.to_str());
            assert_eq!(view.base_branch.as_deref(), Some("main"));
            assert_eq!(view.base_commit.as_deref(), Some(base_commit.as_str()));
            assert!(view.ephemeral);
            assert_eq!(git(&expected, &["rev-parse", "HEAD"]), base_commit);
            assert!(matches!(
                ticketry_provider::provider_contract(ticketry_provider::Provider::Codex)
                    .inspect_directory_trust(ticketry_provider::DirectoryTrustContext {
                        directory: &expected,
                        trust_file: None,
                        executable: None
                    }),
                ticketry_provider::DirectoryTrustInspection::Trusted
            ));
            assert_eq!(launch_directory(&database, child).await, expected);
        }
    }
    if !parallel {
        assert_eq!(
            launch_directory(&database, fixture::READY_FIRST).await,
            repository
        );
    }
    harness.shutdown().await;
}

async fn launch_directory(
    database: &sea_orm::DatabaseConnection,
    child: &str,
) -> std::path::PathBuf {
    use ticketry_launch::{LaunchPathsRequest, LaunchPathsService, LaunchScope};
    let paths = LaunchPathsService::new(database.clone())
        .resolve(LaunchPathsRequest {
            version: 1,
            scope: LaunchScope::Task,
            agent_run_id: "mcp-placement-observation".to_owned(),
            project_id: fixture::CAMPAIGN_PROJECT.to_owned(),
            module_id: Some(fixture::CAMPAIGN_MODULE.to_owned()),
            task_id: Some(child.to_owned()),
            document_id: None,
        })
        .await
        .unwrap();
    paths.working_directory.unwrap().into()
}
