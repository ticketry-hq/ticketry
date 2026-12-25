//! The automatic name of a Codex conversation that runs in a T3 chat, through
//! the composed schema: a real `agent_run_create`, then the title query. Such
//! a run has no provider session id, so Codex itself is never the source.
//! A stand-in host answers what T3 calls the chat; reading that from T3 is
//! covered in ticketry-chat-host.

use crate::common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::terminal_lifecycle_harness::{TerminalLifecycleHarness, MODULE_ID, PROJECT_ID};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_launch::{ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

const INSTRUCTIONS: &str = "Read the house rules before you answer.";

#[derive(Default)]
struct NamingHost {
    name: Mutex<Option<String>>,
    unreachable: Mutex<bool>,
    /// A person renames the run while the host is answering.
    renamed_meanwhile: Mutex<Option<DatabaseConnection>>,
}

#[async_trait]
impl LaunchPreparationParticipant for NamingHost {
    async fn prepare_in(
        &self,
        _transaction: &DatabaseTransaction,
        _intent: &LaunchIntent,
        _reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for NamingHost {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _request: ChatStartRequest) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Live)
    }
    async fn deliver(&self, _: &str, _: &str, _: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn chat_name(&self, run: &str) -> Result<Option<String>, RunHostError> {
        if *self.unreachable.lock().unwrap() {
            return Err(RunHostError::Unavailable);
        }
        let meanwhile = self.renamed_meanwhile.lock().unwrap().take();
        if let Some(database) = meanwhile {
            let mine = Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE agent_runs SET conversation_title = 'Mine' WHERE id = ?",
                [run.into()],
            );
            database.execute_raw(mine).await.unwrap();
        }
        Ok(self.name.lock().unwrap().clone())
    }
}

struct Fixture {
    harness: TerminalLifecycleHarness,
    database: DatabaseConnection,
    host: Arc<NamingHost>,
    _folder: tempfile::TempDir,
}

impl Fixture {
    async fn start() -> Self {
        let harness = TerminalLifecycleHarness::start().await;
        ticketry_settings::publish_readiness(
            harness.data_directory(),
            &ticketry_settings::Slice2Readiness::complete(),
        )
        .unwrap();
        let database = harness.database().await;
        database
            .execute_unprepared(&format!(
                r#"UPDATE worktracker_provider SET activated = 1 WHERE slug IN ('codex', 'claude');
                   DELETE FROM app_settings WHERE scope = 'host'
                     AND "key" IN ('provider_catalog', 'instant_launch');
                   INSERT INTO app_settings VALUES
                     ('host', 'provider_catalog',
                      '{{"global_default":{{"provider":"codex","model":"gpt-5.6"}}}}', CURRENT_TIMESTAMP),
                     ('host', 'instant_launch', '{}', CURRENT_TIMESTAMP);"#,
                json!({"initial_prompt": INSTRUCTIONS, "auto_close": false})
            ))
            .await
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        ticketry_work_management::ModuleLinkStore::new(database.clone())
            .set(MODULE_ID, folder.path().to_str().unwrap())
            .await
            .unwrap();
        let host = Arc::new(NamingHost::default());
        harness.chat_host_slot().install(host.clone());
        Self {
            harness,
            database,
            host,
            _folder: folder,
        }
    }

    async fn launched(&self, prompt: &str, provider: Option<&str>) -> String {
        let mut input = json!({"clientRequestId": prompt, "projectId": PROJECT_ID,
                               "moduleId": MODULE_ID, "prompt": prompt});
        if let Some(provider) = provider {
            input["provider"] = json!(provider);
        }
        let response = self
            .harness
            .graphql(
                "mutation Create($input: AgentRunCreateInput!) {
                   run: agent_run_create(input: $input) { id host agent providerSessionId initialPrompt }
                 }",
                json!({ "input": input }),
            )
            .await;
        let run = &response["data"]["run"];
        assert_eq!(run["host"], "t3_thread", "{response}");
        assert_eq!(run["agent"], provider.unwrap_or("codex"));
        assert_eq!(run["providerSessionId"], Value::Null);
        assert_eq!(run["initialPrompt"], format!("{INSTRUCTIONS}\n\n{prompt}"));
        run["id"].as_str().unwrap().to_owned()
    }

    fn t3_calls_it(&self, name: &str) {
        *self.host.name.lock().unwrap() = Some(name.to_owned());
    }

    async fn title(&self, run: &str) -> Value {
        let response = self
            .harness
            .graphql(
                "query Title($run: String!) { title: instant_run_ticket_title(agent_run_id: $run) }",
                json!({ "run": run }),
            )
            .await;
        assert_eq!(response["errors"], Value::Null, "{response}");
        response["data"]["title"].clone()
    }
}

#[tokio::test]
async fn a_codex_chat_takes_the_name_its_t3_thread_has() {
    let fixture = Fixture::start().await;
    let run = fixture.launched("why is the sky blue at noon", None).await;
    assert_eq!(
        fixture.title(&run).await,
        Value::Null,
        "T3 has not named it"
    );

    fixture.t3_calls_it("  Colour of the sky ");
    assert_eq!(fixture.title(&run).await, "Colour of the sky");

    *fixture.host.unreachable.lock().unwrap() = true;
    assert_eq!(fixture.title(&run).await, Value::Null, "names are cosmetic");
}

#[tokio::test]
async fn the_start_of_the_prompt_is_no_name() {
    let fixture = Fixture::start().await;
    let run = fixture.launched("why is the sky blue at noon", None).await;
    for repeated in ["Read the  house rules", "why is\nthe sky blue"] {
        fixture.t3_calls_it(repeated);
        assert_eq!(fixture.title(&run).await, Value::Null, "{repeated}");
    }
}

#[tokio::test]
async fn a_name_the_person_gave_wins_also_over_an_answer_on_its_way() {
    let fixture = Fixture::start().await;
    fixture.t3_calls_it("Colour of the sky");
    let run = fixture.launched("why is the sky blue at noon", None).await;
    *fixture.host.renamed_meanwhile.lock().unwrap() = Some(fixture.database.clone());
    assert_eq!(
        fixture.title(&run).await,
        Value::Null,
        "renamed during the read"
    );
    assert_eq!(fixture.title(&run).await, Value::Null, "renamed before it");
}

#[tokio::test]
async fn only_codex_conversations_are_named_this_way() {
    let fixture = Fixture::start().await;
    fixture.t3_calls_it("Colour of the sky");
    let run = fixture
        .launched("why is the sky blue at noon", Some("claude"))
        .await;
    assert_eq!(fixture.title(&run).await, Value::Null);
}
