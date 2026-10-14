//! Review launch resolution after the journalled sweep removes a run checkout.

use super::*;
use sea_orm::{EntityTrait, Schema};
use ticketry_entities::{
    agent_run, session, stage_pipeline_run, stage_pipeline_step_attempt, worktree,
};
use ticketry_workspace_runtime::{
    install_workspace_operations, RepositoryLocks, WorkspaceOperationJournal,
    WorktreeDiscardService,
};

const CHILD_WORKTREE: &str = "70000000000000000000000000000002";
const REVIEW: &str = "40000000000000000000000000000002";

async fn integrate_and_cleanup(fixture: &Fixture, destination: &Path) -> String {
    let child = fixture.index_child_worktree("active").await;
    let base_branch = git(&["symbolic-ref", "--short", "HEAD"], destination);
    let base_commit = git(&["rev-parse", "HEAD"], destination);
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE worktrees SET base_branch='{base_branch}', base_commit='{base_commit}' WHERE id='{CHILD_WORKTREE}'"
        ))
        .await
        .expect("record the intended integration destination before child work");
    std::fs::write(child.join("reviewed-change.txt"), "integrated child work\n")
        .expect("write the child's implementation");
    git(&["add", "reviewed-change.txt"], &child);
    git(&["commit", "-m", "child implementation"], &child);
    let tip = git(&["rev-parse", "HEAD"], &child);
    git(
        &["merge", "--ff-only", "wt/CODIN-882-child-task"],
        destination,
    );

    let database = &fixture.database;
    let builder = database.get_database_backend();
    let schema = Schema::new(builder);
    for table in [
        schema.create_table_from_entity(agent_run::Entity),
        schema.create_table_from_entity(session::Entity),
        schema.create_table_from_entity(stage_pipeline_run::Entity),
        schema.create_table_from_entity(stage_pipeline_step_attempt::Entity),
    ] {
        database
            .execute_raw(builder.build(&table))
            .await
            .expect("install execution tables");
    }
    install_workspace_operations(database)
        .await
        .expect("install discard journal");
    database
        .execute_unprepared(&format!(
            r#"UPDATE worktrees SET status='integrated' WHERE id='{CHILD_WORKTREE}';
        INSERT INTO stage_pipeline_runs
            (id,decision_id,issue_id,issue_type_id,state_id,workflow_revision,worktree_id,
             checkout_path,launch_configuration,pipeline_snapshot,status,current_step_index,
             created_at,updated_at)
        VALUES ('pipeline','decision','{CHILD_TASK}','{TASK_TYPE}','{BACKLOG}',1,
            '{CHILD_WORKTREE}','{child}','{{}}','[]','passed',0,'now','now');
        INSERT INTO stage_pipeline_step_attempts
            (id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,
             created_at,updated_at,merge_phase,integrated_range)
        VALUES ('merge-attempt','pipeline','merge',0,1,'merge','merge','passed',
            'now','now','integrated','{base}..{tip}');
        INSERT INTO worktracker_state VALUES
            ('{REVIEW}','{PROJECT}','Review','started','',1,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
        UPDATE worktracker_issue SET state_id='{REVIEW}' WHERE id='{CHILD_TASK}';"#,
            child = child.display(),
            base = fixture.base_commit,
        ))
        .await
        .expect("record the integrated range and enter Review");

    let discard = WorktreeDiscardService::new(
        database.clone(),
        WorkspaceOperationJournal::new(database.clone()),
        None,
        RepositoryLocks::shared(),
    );
    assert_eq!(
        discard
            .sweep_integrated()
            .await
            .expect("sweep integrated checkout"),
        1
    );
    assert!(
        !child.exists(),
        "the Review launch must happen after cleanup"
    );
    assert_eq!(
        git(
            &["branch", "--list", "wt/CODIN-882-child-task"],
            &fixture.repository_root
        ),
        ""
    );
    assert!(worktree::Entity::find_by_id(CHILD_WORKTREE)
        .one(database)
        .await
        .unwrap()
        .is_none());
    tip
}

fn assert_integrated_work(paths: &serde_json::Value, destination: &Path, tip: &str) {
    assert_eq!(
        paths["working_directory"],
        destination.display().to_string()
    );
    let resolved = PathBuf::from(paths["working_directory"].as_str().unwrap());
    assert_eq!(git(&["rev-parse", "HEAD"], &resolved), tip);
    assert_eq!(
        std::fs::read_to_string(resolved.join("reviewed-change.txt")).unwrap(),
        "integrated child work\n"
    );
}

#[tokio::test]
async fn review_after_cleanup_uses_the_ancestor_checkout_with_integrated_commits() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return; // Integration and automatic cleanup are Core capabilities.
    }
    let fixture = fixture().await;
    let ancestor = fixture.index_worktree("active").await;
    let tip = integrate_and_cleanup(&fixture, &ancestor).await;
    assert_eq!(
        git(&["rev-parse", "refs/heads/main"], &fixture.repository_root),
        fixture.base_commit,
        "ancestor integration must not advance the unrelated main branch"
    );

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_integrated_work(&paths, &ancestor, &tip);
    assert_eq!(paths["worktree"]["used"], true);
    assert_eq!(paths["worktree"]["is_shared"], true);
    assert_eq!(paths["design_directory_relative"], CHILD_DESIGN_DIR);
}

#[tokio::test]
async fn review_after_cleanup_uses_the_module_checkout_with_integrated_commits() {
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        return; // Integration and automatic cleanup are Core capabilities.
    }
    let fixture = fixture().await;
    let module = fixture.module_folder();
    let tip = integrate_and_cleanup(&fixture, &module).await;

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_integrated_work(&paths, &module, &tip);
    assert_eq!(paths["worktree"]["used"], false);
    assert_eq!(paths["design_directory_relative"], CHILD_DESIGN_DIR);
}
