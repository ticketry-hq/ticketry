//! What a person picked for a run, and what their tickets and stages saved.
//!
//! A pick names the model, its account and its effort together, so it replaces
//! the binding's own rather than mixing with it. The Mac and the host each
//! fall through separately. T3 Code's list of accounts and models is the
//! authority for a pick, not Ticketry's catalogue.

use sea_orm::DatabaseConnection;
use ticketry_provider::{provider_contract, Provider};
use ticketry_runs::RunHostKind;
use ticketry_settings::{LaunchChoice, SavedLaunch};

use super::catalog::ProviderSelection;
use super::rows::{PolicyReader, TaskRow};
use super::{CallerScope, LaunchPolicyError, LaunchPolicyRequest};

/// The deepest ticket nesting a saved choice is looked up through.
const MAX_LINEAGE: usize = 32;
const MAX_NOTE_CHARACTERS: usize = 8_000;

/// One run's own choices, from the start box or another Mac's request.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LaunchPick {
    pub choice: Option<LaunchChoice>,
    /// What the person added for the agent.
    pub note: Option<String>,
    /// Talk about the ticket without the stage's own instructions and skills.
    pub just_chat: bool,
    /// The Mac was chosen: run on this one whatever the ticket saved.
    pub here: bool,
}

/// The launch after this run's picks and the saved ones are applied.
#[derive(Default)]
pub(super) struct AppliedPick {
    pub(super) choice: Option<LaunchChoice>,
    pub(super) note: Option<String>,
    pub(super) host: Option<String>,
    /// Another Mac the ticket or stage is set to run on.
    pub(super) run_on_mac: Option<String>,
}

pub(super) async fn apply(
    database: &DatabaseConnection,
    policy: &PolicyReader<'_>,
    request: &LaunchPolicyRequest,
    task: &TaskRow,
    state_id: &str,
    person_id: Option<&str>,
) -> Result<AppliedPick, LaunchPolicyError> {
    // A caller that names a provider is not using the start box.
    let saved = if request.provider_override.is_some() {
        SavedLaunch::default()
    } else {
        saved(database, policy, task, state_id, person_id).await?
    };
    let choice = request.pick.choice.clone().or(saved.choice);
    if choice.as_ref().is_some_and(|choice| !choice.is_valid()) {
        return Err(rejected(
            "launch_choice_invalid",
            "The chosen model is not one Ticketry can start.",
        ));
    }
    let note = request
        .pick
        .note
        .as_deref()
        .map(str::trim)
        .filter(|note| !note.is_empty())
        .map(str::to_owned);
    if note
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE_CHARACTERS)
    {
        return Err(rejected(
            "launch_note_too_long",
            "The note for the agent is too long.",
        ));
    }
    let run_on_mac = match saved.mac_id.filter(|_| !request.pick.here) {
        Some(mac) => (ticketry_settings::local_board_mac_id(database)
            .await?
            .as_deref()
            != Some(mac.as_str()))
        .then_some(mac),
        None => None,
    };
    // Only an automatic start is delivered to the other Mac from here. The
    // start box asks that Mac itself, and nothing else may run it on this one.
    if run_on_mac.is_some()
        && !matches!(
            request.caller_scope,
            CallerScope::AutoStart | CallerScope::Retry
        )
    {
        return Err(rejected(
            "launch_set_to_other_mac",
            "This ticket is set to run on another Mac. Start it from the ticket, or change \
             where it runs.",
        ));
    }
    let mut host = request.host.clone().or(saved.host);
    if let Some(choice) = &choice {
        if choice.provider == Provider::Agy.slug() {
            // Antigravity has no terminal agent here; only T3 Code runs it.
            if host.as_deref() == Some(RunHostKind::Terminal.as_str()) {
                return Err(rejected(
                    "antigravity_chat_only",
                    "Antigravity models run in chat only.",
                ));
            }
            host = Some(RunHostKind::T3Thread.as_str().to_owned());
        }
    }
    Ok(AppliedPick {
        choice,
        note,
        host,
        run_on_mac,
    })
}

async fn saved(
    database: &DatabaseConnection,
    policy: &PolicyReader<'_>,
    task: &TaskRow,
    state_id: &str,
    person_id: Option<&str>,
) -> Result<SavedLaunch, LaunchPolicyError> {
    let choices = ticketry_settings::load_launch_choices(database, person_id).await?;
    let mut lineage = vec![task.id.clone()];
    let mut parent = task.parent_id.clone();
    while let Some(id) = parent.filter(|id| lineage.len() < MAX_LINEAGE && !lineage.contains(id)) {
        parent = policy.parent_of(&id).await?;
        lineage.push(id);
    }
    Ok(choices.resolve(&lineage, &task.issue_type_id, state_id))
}

/// A picked model as the launch's selection. T3 Code decides whether the
/// account has the model, so the catalogue is not consulted.
pub(super) fn selection(choice: &LaunchChoice) -> ProviderSelection {
    ProviderSelection {
        provider: choice.provider.clone(),
        profile: None,
        model: Some(choice.model.clone()),
        reasoning: choice.reasoning.clone(),
        supports_unattended: choice.provider == Provider::Agy.slug()
            || Provider::from_slug(&choice.provider)
                .is_some_and(|provider| provider_contract(provider).metadata().supports_unattended),
    }
}

fn rejected(code: &'static str, message: &'static str) -> LaunchPolicyError {
    LaunchPolicyError::rejected(code, message)
}
