use async_trait::async_trait;
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, EntityTrait, Schema, Set};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use ticketry_agent_execution::{
    install_stage_pipeline_schema, StagePipelineAgent, StagePipelineService,
};
use ticketry_entities::{issue, status_event, worktree};
use ticketry_work_management::{
    CallerScope, LaunchPolicyDecision, ModuleLinkInput, StagePipelineDefinition, StagePipelineStep,
    StagePipelineStepKind,
};

pub fn git(path: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[derive(Default)]
pub struct Agent {
    pub deliveries: Mutex<Vec<(String, String)>>,
    pub successes: Mutex<Vec<String>>,
}
#[async_trait]
impl StagePipelineAgent for Agent {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        _: Option<&str>,
        prompt: String,
        _: &str,
    ) -> Result<String, String> {
        self.deliveries
            .lock()
            .unwrap()
            .push((decision.task_id.clone(), prompt));
        Ok(format!("agent-{}", decision.task_id))
    }
    async fn success(&self, decision: &LaunchPolicyDecision, _: &str) -> Result<(), String> {
        self.successes
            .lock()
            .unwrap()
            .push(decision.task_id.clone());
        Ok(())
    }
}

pub struct Fixture {
    pub _root: tempfile::TempDir,
    pub repo: PathBuf,
    pub db: DatabaseConnection,
    pub agent: Arc<Agent>,
    pub service: StagePipelineService,
}
impl Fixture {
    pub async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.email", "fixture@example.test"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        std::fs::write(repo.join("base"), "base\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-m", "base"]);
        let db = Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared("PRAGMA foreign_keys=OFF")
            .await
            .unwrap();
        let backend = db.get_database_backend();
        let schema = Schema::new(backend);
        db.execute_raw(backend.build(&schema.create_table_from_entity(worktree::Entity)))
            .await
            .unwrap();
        db.execute_raw(backend.build(&schema.create_table_from_entity(issue::Entity)))
            .await
            .unwrap();
        // The production outbox supplies this timestamp in its schema. Keep
        // that database contract when lifecycle facts share the pipeline fixture.
        let generated_events = schema.create_table_from_entity(status_event::Entity);
        let mut events = sea_orm::sea_query::Table::create();
        events.table(sea_orm::sea_query::Alias::new("runs_status_events"));
        for mut column in generated_events.get_columns().clone() {
            if column.get_column_name() == "committed_at" {
                column.default(sea_orm::sea_query::Expr::cust("CURRENT_TIMESTAMP"));
            }
            events.col(column);
        }
        db.execute_raw(backend.build(&events)).await.unwrap();
        ticketry_workspace_runtime::install_workspace_operations(&db)
            .await
            .unwrap();
        install_stage_pipeline_schema(&db).await.unwrap();
        let agent = Arc::new(Agent::default());
        let service = StagePipelineService::with_agent(db.clone(), agent.clone());
        Self {
            _root: root,
            repo,
            db,
            agent,
            service,
        }
    }
    /// Install a real lifecycle row for tests that drive terminal facts.
    pub async fn live_agent(&self, issue_id: &str, checkout: &Path) -> String {
        let backend = self.db.get_database_backend();
        let schema = Schema::new(backend);
        self.db
            .execute_raw(
                backend.build(
                    schema
                        .create_table_from_entity(ticketry_entities::agent_run::Entity)
                        .if_not_exists(),
                ),
            )
            .await
            .unwrap();
        self.db
            .execute_raw(
                backend.build(
                    schema
                        .create_table_from_entity(ticketry_entities::session::Entity)
                        .if_not_exists(),
                ),
            )
            .await
            .unwrap();
        let id = format!("agent-{issue_id}");
        ticketry_entities::agent_run::Entity::insert(ticketry_entities::agent_run::ActiveModel {
            id: Set(id.clone()),
            issue_id: Set(issue_id.into()),
            status: Set("running".into()),
            started_at: Set("2026-10-13T00:00:00Z".into()),
            cwd: Set(Some(checkout.to_string_lossy().into_owned())),
            scope: Set("task".into()),
            launch_unattended: Set(false),
            workflow_chat: Set(true),
            ..Default::default()
        })
        .exec(&self.db)
        .await
        .unwrap();
        id
    }
    pub async fn child(&self, id: &str, module: &str) -> PathBuf {
        let path = self._root.path().join(id);
        git(
            &self.repo,
            &["worktree", "add", "-b", id, path.to_str().unwrap()],
        );
        let base = git(&self.repo, &["rev-parse", "main"]);
        worktree::Entity::insert(worktree::ActiveModel {
            id: Set(format!("tree-{id}")),
            task_id: Set(id.into()),
            module_id: Set(Some(module.into())),
            repo_root: Set(self.repo.to_str().unwrap().into()),
            path: Set(path.to_str().unwrap().into()),
            branch: Set(id.into()),
            base_branch: Set("main".into()),
            base_commit: Set(base),
            status: Set("active".into()),
            ephemeral: Set(true),
            created_at: Set("2026-10-13T00:00:00Z".into()),
            updated_at: Set("2026-10-13T00:00:00Z".into()),
            ..Default::default()
        })
        .exec(&self.db)
        .await
        .unwrap();
        let now = chrono::Utc::now().naive_utc();
        issue::Entity::insert(issue::ActiveModel {
            id: Set(id.into()),
            project_id: Set("project".into()),
            r#type: Set("Implementation".into()),
            issue_type_id: Set("type".into()),
            module_id: Set(Some(module.into())),
            state_revision: Set(1),
            name: Set(id.into()),
            sequence_id: Set(1.into()),
            is_archived: Set(false),
            rank: Set("a".into()),
            description: Set(String::new()),
            workspace_tab_order: Set(serde_json::json!([])),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        })
        .exec(&self.db)
        .await
        .unwrap();
        path
    }
    pub fn decision(&self, id: &str, module: &str) -> LaunchPolicyDecision {
        LaunchPolicyDecision {
            chat_environment_id: None,
            version: 3,
            decision_id: format!("decision-{id}"),
            policy_identity: "binding:1".into(),
            policy_version: 1,
            caller_scope: CallerScope::RunNow,
            idempotency_key: format!("request-{id}"),
            handoff: false,
            host: None,
            task_id: id.into(),
            project_id: "project".into(),
            issue_type_id: "type".into(),
            state_id: "implement".into(),
            state_name: Some("Implement".into()),
            prompt: "Build".into(),
            required_skills: vec![],
            stage_skills: vec![],
            provider: "codex".into(),
            profile: None,
            model: None,
            reasoning: None,
            module_link: ModuleLinkInput {
                module_id: module.into(),
                path: Some(self.repo.to_str().unwrap().into()),
            },
            pipeline: Some(StagePipelineDefinition {
                version: 1,
                success_state_id: "review".into(),
                steps: vec![
                    StagePipelineStep {
                        id: "build".into(),
                        kind: StagePipelineStepKind::Agent,
                        name: "Build".into(),
                        prompt: Some("Build".into()),
                        skills: vec![],
                        command: None,
                        timeout_seconds: None,
                    },
                    StagePipelineStep {
                        id: "check".into(),
                        kind: StagePipelineStepKind::Shell,
                        name: "Check".into(),
                        prompt: None,
                        skills: vec![],
                        command: Some("git diff --quiet && git diff --cached --quiet".into()),
                        timeout_seconds: Some(5),
                    },
                    StagePipelineStep {
                        id: "merge".into(),
                        kind: StagePipelineStepKind::Merge,
                        name: "Merge".into(),
                        prompt: None,
                        skills: vec![],
                        command: None,
                        timeout_seconds: None,
                    },
                ],
            }),
            picked: false,
            account: None,
            note: None,
            run_on_mac: None,
        }
    }
}
