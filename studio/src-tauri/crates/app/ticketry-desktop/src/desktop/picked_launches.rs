//! Automatic starts that were set to a model or a Mac: whether it can take
//! them now, and starting them on another Board Mac.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use sea_orm::DatabaseConnection;
use ticketry_agent_execution::BoardLaunchRequest;
use ticketry_chat_host::LaunchAccountOptions;
use ticketry_runs::RunHostKind;
use ticketry_settings::{LaunchAccount, LaunchChoice};
use ticketry_work_management::{
    LaunchPolicyDecision, NotStartedOnMac, PickUnavailable, PickedLaunches, StartedOnMac,
};

use super::{
    board_launch_command::{send_launch, SendFailure},
    launch_options::{ask, local_offer, MacOffer},
};

/// Waiting starts are re-checked every pass; each Mac is asked at most this
/// often for all of them.
const REMEMBER: Duration = Duration::from_secs(30);

type Remembered = HashMap<Option<String>, (Instant, Option<MacOffer>)>;

pub(super) struct DesktopPickedLaunches {
    app: tauri::AppHandle,
    database: DatabaseConnection,
    data_directory: PathBuf,
    offers: Mutex<Remembered>,
}

impl DesktopPickedLaunches {
    pub(super) fn new(
        app: tauri::AppHandle,
        database: DatabaseConnection,
        data_directory: PathBuf,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            database,
            data_directory,
            offers: Mutex::default(),
        })
    }

    /// One Mac's offer (`None` is this Mac), or `None` when it did not answer.
    async fn offer(&self, mac: Option<&str>) -> Option<MacOffer> {
        let key = mac.map(str::to_owned);
        if let Some((read_at, offer)) = self.offers.lock().expect("offers lock").get(&key) {
            if read_at.elapsed() < REMEMBER {
                return offer.clone();
            }
        }
        let offer = self.read_offer(mac).await;
        self.offers
            .lock()
            .expect("offers lock")
            .insert(key, (Instant::now(), offer.clone()));
        offer
    }

    async fn read_offer(&self, mac: Option<&str>) -> Option<MacOffer> {
        let (host, environment) = super::board_readiness::selected_local_host(&self.app).ok()?;
        let Some(mac) = mac else {
            return local_offer(&self.database, &host)
                .await
                .map(|(offer, _)| offer);
        };
        let local = ticketry_settings::local_board_actor(&self.database)
            .await
            .ok()??;
        ask(
            &host,
            &environment,
            &self.data_directory,
            &local.mac_id,
            mac,
        )
        .await
        .ok()
    }

    async fn mac_name(&self, mac: &str) -> String {
        ticketry_settings::board_actor_for_mac(&self.database, mac)
            .await
            .ok()
            .flatten()
            .map_or_else(|| "the other Mac".to_owned(), |actor| actor.mac_name)
    }

    /// Whether the run goes to chat, where the account and model come from T3
    /// Code. A terminal run uses the Mac's own sign-in instead.
    async fn is_chat(&self, decision: &LaunchPolicyDecision) -> bool {
        match decision.host.as_deref() {
            Some(host) => host == RunHostKind::T3Thread.as_str(),
            None => ticketry_settings::load_instant_launch_settings(&self.database)
                .await
                .is_ok_and(|settings| settings.default_host == RunHostKind::T3Thread.as_str()),
        }
    }
}

/// Whether one Mac's accounts can run `model`, on the named account or, when
/// none is named, on any the provider has there.
pub(super) fn offers(
    accounts: &[LaunchAccountOptions],
    provider: &str,
    account: Option<&LaunchAccount>,
    model: &str,
) -> bool {
    match account {
        Some(chosen) => LaunchAccountOptions::find(accounts, provider, chosen)
            .is_some_and(|account| account.usable() && account.has_model(model)),
        None => accounts.iter().any(|account| {
            account.provider == provider && account.usable() && account.has_model(model)
        }),
    }
}

#[async_trait::async_trait]
impl PickedLaunches for DesktopPickedLaunches {
    async fn check(&self, decision: &LaunchPolicyDecision) -> Result<(), PickUnavailable> {
        let mac = decision.run_on_mac.as_deref();
        if mac.is_none() && !self.is_chat(decision).await {
            return Ok(());
        }
        let name = match mac {
            Some(mac) => self.mac_name(mac).await,
            None => "this Mac".to_owned(),
        };
        let Some(offer) = self.offer(mac).await else {
            return Err(PickUnavailable::Mac(match mac {
                Some(_) => format!("Waiting for {name}, which this Mac cannot reach right now."),
                None => "Waiting for T3 Code to be running on this Mac.".to_owned(),
            }));
        };
        if mac.is_some() && !offer.accepts_launches {
            return Err(PickUnavailable::Mac(format!(
                "Waiting for {name} to allow agents started from other Macs."
            )));
        }
        let model = decision.model.as_deref().unwrap_or_default();
        if decision.picked
            && !offers(
                &offer.accounts,
                &decision.provider,
                decision.account.as_ref(),
                model,
            )
        {
            let account = decision
                .account
                .as_ref()
                .map(|account| format!(" on {}", account.name))
                .unwrap_or_default();
            return Err(PickUnavailable::Model(format!(
                "Waiting for {model}{account}, which isn’t available on {name} right now."
            )));
        }
        Ok(())
    }

    async fn start_on_mac(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> Result<StartedOnMac, NotStartedOnMac> {
        let mac = decision.run_on_mac.as_deref().unwrap_or_default();
        let choice = decision
            .picked
            .then(|| {
                decision.model.clone().map(|model| LaunchChoice {
                    provider: decision.provider.clone(),
                    account: decision.account.clone(),
                    model,
                    reasoning: decision.reasoning.clone(),
                })
            })
            .flatten();
        let sent = send_launch(
            &self.app,
            &self.database,
            &self.data_directory,
            mac,
            |person_id| BoardLaunchRequest {
                request_id: decision.decision_id.clone(),
                work_item_id: decision.task_id.clone(),
                person_id,
                host: Some(RunHostKind::T3Thread),
                choice,
                note: decision.note.clone(),
                just_chat: false,
                state_id: Some(decision.state_id.clone()),
            },
        )
        .await;
        match sent {
            Ok(accepted) => Ok(StartedOnMac {
                agent_run_id: accepted.run_id,
            }),
            Err(SendFailure::Refused(refusal)) => {
                let message = format!("{} could not start it.", refusal.mac_name);
                Err(if asks_again(&refusal.code) {
                    NotStartedOnMac::AskAgain(message)
                } else {
                    NotStartedOnMac::Refused {
                        code: refusal.code,
                        message,
                    }
                })
            }
            Err(SendFailure::Unreachable(name) | SendFailure::Unconfirmed(name)) => Err(
                NotStartedOnMac::AskAgain(format!("{name} cannot be reached right now.")),
            ),
        }
    }
}

/// Refusals that pass on their own: the ticket's move is still syncing, or
/// the Mac is still coming up.
fn asks_again(code: &str) -> bool {
    matches!(
        code,
        ticketry_agent_execution::REMOTE_LAUNCH_BEHIND
            | "launch_model_unavailable"
            | "provider_sign_in_unavailable"
            | "chat_host_unavailable"
            | "remote_launch_destination_unavailable"
            | "remote_launch_storage_failed"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str, name: &str, enabled: bool) -> LaunchAccountOptions {
        serde_json::from_value(serde_json::json!({
            "id": id, "provider": "claude", "name": name, "enabled": enabled, "signedIn": true,
            "models": [{ "slug": "claude-opus-5-5", "name": "Opus 5.5", "aliases": [],
                "isDefault": true, "isHidden": false, "efforts": [], "defaultEffort": null }]
        }))
        .unwrap()
    }

    #[test]
    fn another_mac_is_matched_by_account_name_and_never_by_a_different_account() {
        let mini = [
            account("claudeAgent", "Claude", false),
            account("team", "team", true),
        ];
        let team = LaunchAccount {
            id: Some("claudeAgent_2".into()),
            name: "Team".into(),
        };
        let eds = LaunchAccount {
            id: Some("claudeAgent_eds".into()),
            name: "EDS".into(),
        };
        assert!(offers(&mini, "claude", Some(&team), "claude-opus-5-5"));
        assert!(!offers(&mini, "claude", Some(&eds), "claude-opus-5-5"));
        assert!(!offers(&mini, "claude", Some(&team), "gpt-6.3-astra"));
        assert!(offers(&mini, "claude", None, "claude-opus-5-5"));
        assert!(!offers(&mini, "codex", None, "claude-opus-5-5"));
    }

    #[test]
    fn a_ticket_still_syncing_is_asked_again() {
        assert!(asks_again(ticketry_agent_execution::REMOTE_LAUNCH_BEHIND));
        assert!(!asks_again("remote_launch_pipeline_unsupported"));
    }
}
