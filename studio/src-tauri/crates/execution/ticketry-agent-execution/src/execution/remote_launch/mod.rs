//! A peer requests one ordinary local launch. Only the link adapter supplies
//! the source Mac identity and only this Mac resolves launch inputs.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, SqliteTransactionMode, TransactionOptions,
    TransactionTrait,
};
use ticketry_launch::{resolve_ticket_host, TerminalLaunchKind};
use ticketry_runs::{
    board_launch_receipt, board_launch_start_refusal, record_board_launch_receipt,
    BoardLaunchReceipt, RunHostKind, RunsServices,
};
use ticketry_settings::{
    board_actor_for_mac, has_departed, load_instant_launch_settings_for_person, local_board_actor,
    require_remote_launch_consent, BoardActor, LaunchAccount,
};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    load_by_identity, record, CallerScope, LaunchPick, LaunchPolicyDecision, LaunchPolicyRequest,
    LaunchPolicyResolver,
};

use super::{launch_delivery, run_now::chat_preflight};

/// The destination's copy of the ticket has not reached the state yet.
pub const REMOTE_LAUNCH_BEHIND: &str = "remote_launch_ticket_behind";

mod operation_registry;
mod request;

pub use request::{BoardLaunchAccepted, BoardLaunchRefusal, BoardLaunchRequest};

#[async_trait::async_trait]
pub trait LocalProviderSignIn: Send + Sync {
    async fn usable(&self, provider: &str, profile: Option<&str>) -> bool;

    /// Whether this Mac has a picked model on its account now.
    async fn offers(&self, provider: &str, account: Option<&LaunchAccount>, model: &str) -> bool;
}

pub struct BoardLaunchDestination<'a> {
    database: &'a DatabaseConnection,
    launch: &'a TerminalLaunchService,
    cleanup: &'a TerminalCleanupService,
    sign_in: &'a dyn LocalProviderSignIn,
    chat_environment_id: Option<&'a str>,
}

impl<'a> BoardLaunchDestination<'a> {
    pub fn new(
        database: &'a DatabaseConnection,
        launch: &'a TerminalLaunchService,
        cleanup: &'a TerminalCleanupService,
        sign_in: &'a dyn LocalProviderSignIn,
    ) -> Self {
        Self {
            database,
            launch,
            cleanup,
            sign_in,
            chat_environment_id: None,
        }
    }

    /// A Board launch on a desktop uses the destination's own T3 endpoint.
    pub fn with_local_chat_environment(mut self, environment_id: &'a str) -> Self {
        self.chat_environment_id = Some(environment_id);
        self
    }

    pub async fn receive(
        &self,
        authenticated_mac_id: &str,
        request: BoardLaunchRequest,
    ) -> Result<BoardLaunchAccepted, BoardLaunchRefusal> {
        debug_assert_eq!(
            operation_registry::LAUNCH_ON_BOARD_MAC.field,
            "launch_on_board_mac"
        );
        debug_assert!(!operation_registry::LAUNCH_ON_BOARD_MAC.reason.is_empty());
        let owner = local_board_actor(self.database)
            .await
            .ok()
            .flatten()
            .ok_or_else(|| BoardLaunchRefusal {
                mac_name: "This Mac".into(),
                code: "remote_launch_destination_unavailable".into(),
            })?;
        self.launch_for_peer(&owner, authenticated_mac_id, request)
            .await
            .map_err(|code| BoardLaunchRefusal {
                mac_name: owner.mac_name,
                code,
            })
    }

    async fn launch_for_peer(
        &self,
        destination: &BoardActor,
        source_mac: &str,
        request: BoardLaunchRequest,
    ) -> Result<BoardLaunchAccepted, String> {
        let request = request.validated().ok_or("remote_launch_invalid_request")?;
        let source = authenticated_actor(self.database, source_mac, destination, &request).await?;
        let key = request.key(source_mac);
        let receipt = match board_launch_receipt(self.database, &key)
            .await
            .map_err(storage)?
        {
            Some(accepted) => compare_receipt(accepted, &request, source_mac)?,
            None => {
                require_remote_launch_consent(self.database)
                    .await
                    .map_err(|error| error.code())?;
                let decision = self.resolve(&request, &source, &key).await?;
                self.admit(destination, &source, &request, &decision, &key)
                    .await?
            }
        };

        if let Some(effect) = RunsServices::new(self.database.clone())
            .effects()
            .effects()
            .find(&receipt.effect_id)
            .await
            .map_err(storage)?
            .filter(|effect| effect.state == "applied")
        {
            if effect.agent_run_id != receipt.run_id {
                return Err("remote_launch_storage_failed".into());
            }
            return Ok(BoardLaunchAccepted {
                mac_name: destination.mac_name.clone(),
                run_id: receipt.run_id,
                host: RunHostKind::parse(&effect.host).ok_or("remote_launch_storage_failed")?,
            });
        }

        let decision = load_by_identity(self.database, CallerScope::Interactive.as_str(), &key)
            .await
            .map_err(storage)?
            .ok_or("remote_launch_storage_failed")?;
        // The receipt reserves the identity. Until the effect is applied, a
        // retry can start a provider and still needs the destination's consent.
        if let Some(refusal) = board_launch_start_refusal(self.database, &key)
            .await
            .map_err(storage)?
        {
            return Err(refusal.code().to_owned());
        }
        let launched =
            launch_delivery::execute(self.database, self.launch, self.cleanup, &decision)
                .await
                .map_err(launch_error)?;
        if launched.agent_run_id != receipt.run_id {
            return Err("remote_launch_storage_failed".into());
        }
        Ok(BoardLaunchAccepted {
            mac_name: destination.mac_name.clone(),
            run_id: launched.agent_run_id,
            host: launched.host,
        })
    }

    async fn resolve(
        &self,
        request: &BoardLaunchRequest,
        person: &BoardActor,
        key: &str,
    ) -> Result<LaunchPolicyDecision, String> {
        let mut decision = LaunchPolicyResolver::new(self.database.clone())
            .resolve_for_person(
                LaunchPolicyRequest {
                    chat_environment_id: self.chat_environment_id.map(str::to_owned),
                    task_id: request.work_item_id.clone(),
                    destination_state_id: None,
                    provider_override: None,
                    caller_scope: CallerScope::Interactive,
                    idempotency_key: key.to_owned(),
                    handoff: false,
                    host: request.host.map(|host| host.as_str().to_owned()),
                    pick: LaunchPick {
                        choice: request.choice.clone(),
                        note: request.note.clone(),
                        just_chat: request.just_chat,
                        here: true,
                    },
                },
                &person.person_id,
            )
            .await
            .map_err(|error| error.code().to_owned())?;
        // A stage pipeline allocates a different run identity for its steps.
        // This receipt reserves the ordinary Launch Effect.
        if decision.pipeline.is_some() {
            return Err("remote_launch_pipeline_unsupported".into());
        }
        if request
            .state_id
            .as_deref()
            .is_some_and(|state| compact(state) != compact(&decision.state_id))
        {
            return Err(REMOTE_LAUNCH_BEHIND.into());
        }
        if decision.picked {
            let model = decision.model.as_deref().unwrap_or_default();
            if !self
                .sign_in
                .offers(&decision.provider, decision.account.as_ref(), model)
                .await
            {
                return Err("launch_model_unavailable".into());
            }
        } else if !self
            .sign_in
            .usable(&decision.provider, decision.profile.as_deref())
            .await
        {
            return Err("provider_sign_in_unavailable".into());
        }
        let preferences = load_instant_launch_settings_for_person(self.database, &person.person_id)
            .await
            .map_err(storage)?;
        let host = resolve_ticket_host(
            request.host,
            &preferences,
            self.launch.chat_host(),
            self.chat_environment_id,
        )
        .map_err(|error| error.code_str())?;
        decision.host = Some(host.as_str().to_owned());
        chat_preflight(
            self.database,
            self.launch.chat_host(),
            &decision.task_id,
            &decision,
        )
        .await
        .map_err(|error| error.code)?;
        Ok(decision)
    }

    async fn admit(
        &self,
        owner: &BoardActor,
        source: &BoardActor,
        request: &BoardLaunchRequest,
        decision: &LaunchPolicyDecision,
        key: &str,
    ) -> Result<BoardLaunchReceipt, String> {
        let transaction = self
            .database
            .begin_with_options(TransactionOptions {
                sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                ..Default::default()
            })
            .await
            .map_err(storage)?;
        let person = authenticated_actor(&transaction, &source.mac_id, owner, request).await?;
        if let Some(existing) = board_launch_receipt(&transaction, key)
            .await
            .map_err(storage)?
        {
            return compare_receipt(existing, request, &source.mac_id);
        }
        require_remote_launch_consent(&transaction)
            .await
            .map_err(|error| error.code())?;

        let terminal_request = launch_delivery::request(
            decision,
            TerminalLaunchKind::Task,
            None,
            decision.prompt.clone(),
            decision
                .host
                .as_deref()
                .and_then(RunHostKind::parse)
                .ok_or("remote_launch_storage_failed")?,
        );
        let receipt = BoardLaunchReceipt {
            launch_key: key.to_owned(),
            source_mac_id: source.mac_id.clone(),
            issue_id: request.work_item_id.clone(),
            person_id: person.person_id,
            person_name: person.person_name,
            requested_host: request.host.map(|host| host.as_str().to_owned()),
            run_id: terminal_request.agent_run_id(),
            effect_id: terminal_request.effect_id(),
        };
        record_board_launch_receipt(&transaction, &receipt)
            .await
            .map_err(storage)?;
        let recorded = record(&transaction, decision).await.map_err(storage)?;
        if recorded.decision_id != decision.decision_id {
            return Err("remote_launch_request_conflict".into());
        }
        transaction.commit().await.map_err(storage)?;
        Ok(receipt)
    }
}

async fn authenticated_actor(
    database: &impl ConnectionTrait,
    mac_id: &str,
    destination: &BoardActor,
    request: &BoardLaunchRequest,
) -> Result<BoardActor, String> {
    if mac_id == destination.mac_id
        || has_departed(database, &destination.mac_id)
            .await
            .map_err(storage)?
        || has_departed(database, mac_id).await.map_err(storage)?
    {
        return Err("remote_launch_peer_unavailable".into());
    }
    let source = board_actor_for_mac(database, mac_id)
        .await
        .map_err(storage)?
        .ok_or("remote_launch_peer_unavailable")?;
    if source.person_id != request.person_id {
        return Err("remote_launch_person_mismatch".into());
    }
    Ok(source)
}

fn compare_receipt(
    receipt: BoardLaunchReceipt,
    request: &BoardLaunchRequest,
    source_mac: &str,
) -> Result<BoardLaunchReceipt, String> {
    if !request.matches(&receipt, source_mac) {
        return Err("remote_launch_request_conflict".into());
    }
    Ok(receipt)
}

fn compact(id: &str) -> String {
    id.replace('-', "").to_ascii_lowercase()
}

fn storage(_: impl std::fmt::Display) -> String {
    "remote_launch_storage_failed".into()
}

fn launch_error(code: String) -> String {
    match code.as_str() {
        "module_folder_unusable"
        | "chat_host_unavailable"
        | "chat_provider_unsupported"
        | "chat_profile_unsupported"
        | "chat_account_unavailable"
        | "chat_folder_not_a_checkout"
        | "terminal_launch_busy" => code,
        _ => "remote_launch_failed".into(),
    }
}
