//! Child-owned checkout selection through the public launch paths boundary.

use super::*;

const GRANDCHILD_TASK: &str = "60000000000000000000000000000003";

impl Fixture {
    pub(super) async fn index_child_worktree(&self, status: &str) -> PathBuf {
        let path = self.directory.path().join("checkouts/CODIN-882-child");
        git(
            &[
                "worktree",
                "add",
                "-b",
                "wt/CODIN-882-child-task",
                &path.display().to_string(),
                &self.base_commit,
            ],
            &self.repository_root,
        );
        self.database
            .execute_unprepared(&format!(
                r#"INSERT INTO worktrees VALUES (
                    '70000000000000000000000000000002', '{CHILD_TASK}', 'meml', '{PROJECT}',
                    '{MODULE}', 882, '{repository}', '{path}', 'wt/CODIN-882-child-task',
                    'main', '{base}', '{status}', 1,
                    '2026-08-01T00:00:00+00:00', '2026-08-01T00:00:00+00:00', NULL
                );"#,
                repository = self.repository_root.display(),
                path = path.display(),
                base = self.base_commit,
            ))
            .await
            .expect("index the child checkout");
        path
    }

    async fn add_grandchild(&self) {
        self.database
            .execute_unprepared(&format!(
                r#"INSERT INTO worktracker_issue
                    (id, project_id, type, issue_type_id, parent_id, module_id, state_id,
                     state_revision, name, sequence_id, is_archived, rank, description,
                     workspace_tab_order, created_at, updated_at)
                VALUES ('{GRANDCHILD_TASK}', '{PROJECT}', 'task', '{TASK_TYPE}', '{CHILD_TASK}',
                    '{MODULE}', '{BACKLOG}', 1, 'Grandchild task', 883, 0, 'zb', '', '[]',
                    CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);"#,
            ))
            .await
            .expect("add a descendant of the child owner");
    }
}

#[tokio::test]
async fn a_child_with_its_own_checkout_launches_there() {
    let fixture = fixture().await;
    let parent_checkout = fixture.index_worktree("active").await;
    let child_checkout = fixture.index_child_worktree("active").await;

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
            child_checkout.display().to_string()
        } else {
            parent_checkout.display().to_string()
        }
    );
}

#[tokio::test]
async fn a_descendant_launches_in_the_nearest_child_owned_checkout() {
    let fixture = fixture().await;
    let parent_checkout = fixture.index_worktree("active").await;
    let child_checkout = fixture.index_child_worktree("active").await;
    fixture.add_grandchild().await;

    let paths = fixture.resolve(task_request(GRANDCHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        if ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
            child_checkout.display().to_string()
        } else {
            parent_checkout.display().to_string()
        }
    );
}

#[tokio::test]
async fn an_integrated_child_launches_in_its_active_ancestor_checkout() {
    let fixture = fixture().await;
    let parent_checkout = fixture.index_worktree("active").await;
    fixture.index_child_worktree("integrated").await;

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        parent_checkout.display().to_string()
    );
}

#[tokio::test]
async fn a_descendant_of_an_integrated_child_launches_in_its_conflict_ancestor_checkout() {
    let fixture = fixture().await;
    let parent_checkout = fixture.index_worktree("conflict").await;
    fixture.index_child_worktree("integrated").await;
    fixture.add_grandchild().await;

    let paths = fixture.resolve(task_request(GRANDCHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        parent_checkout.display().to_string()
    );
}

#[tokio::test]
async fn an_integrated_child_without_an_ancestor_checkout_launches_in_the_module_checkout() {
    let fixture = fixture().await;
    fixture.index_child_worktree("integrated").await;

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        fixture.module_folder().display().to_string()
    );
}

#[tokio::test]
async fn an_integrated_ancestor_does_not_supply_a_launch_checkout() {
    let fixture = fixture().await;
    fixture.index_worktree("integrated").await;
    fixture.index_child_worktree("integrated").await;

    let paths = fixture.resolve(task_request(CHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        fixture.module_folder().display().to_string()
    );
}

#[tokio::test]
async fn a_descendant_without_an_intermediate_record_launches_in_the_top_level_checkout() {
    let fixture = fixture().await;
    let parent_checkout = fixture.index_worktree("active").await;
    fixture.add_grandchild().await;

    let paths = fixture.resolve(task_request(GRANDCHILD_TASK)).await;

    assert_eq!(
        paths["working_directory"],
        parent_checkout.display().to_string()
    );
}
