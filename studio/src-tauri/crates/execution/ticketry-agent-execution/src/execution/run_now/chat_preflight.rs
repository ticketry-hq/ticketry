//! Run Now's host check before the guarded transition commits (D-10).
//!
//! A Run Now whose run would go to the chat host must be one the host can
//! take now; otherwise it is refused while the Story still sits in Ideas, so
//! the person can pick another host without anything having moved. The
//! ticket's folder is checked too: a chat thread opens on the branch checked
//! out there, so a folder that is not a Git checkout on a branch is refused
//! `chat_folder_not_a_checkout` (D-33). A host lost after this check is the
//! committed late failure, with the chat code.

use sea_orm::DatabaseConnection;

use ticketry_launch::{
    admit_chat_ticket, chat_ticket_checkout, resolve_ticket_host, ChatHostSlot,
    LaunchAuthorityError, LaunchAuthorityErrorCode, TerminalLaunchErrorCode,
};
use ticketry_runs::RunHostKind;
use ticketry_work_management::LaunchPolicyDecision;

use super::refusals::{refusal, storage_refusal};
use super::RunNowRefusal;

const CHAT_REMEDY: &str = "Run it in a terminal, or start the chat host and try again.";

/// Refuses, before anything commits, a Run Now or Run item whose resolved
/// host is Chat and that the chat host cannot take: not installed or not accepting, a
/// provider it cannot run, a profile, or a folder with no branch checked out.
pub(crate) async fn chat_preflight(
    database: &DatabaseConnection,
    chat_host: &ChatHostSlot,
    target: &str,
    decision: &LaunchPolicyDecision,
) -> Result<(), RunNowRefusal> {
    let choice = decision.host.as_deref().and_then(RunHostKind::parse);
    let settings = ticketry_settings::load_instant_launch_settings(database)
        .await
        .map_err(|error| storage_refusal(target, error.to_string()))?;
    let host = resolve_ticket_host(choice, &settings, chat_host, decision.chat_environment_id.as_deref()).map_err(|error| {
        refusal(
            target.to_owned(),
            error.code_str(),
            error.to_string(),
            Some(CHAT_REMEDY),
            None,
        )
    })?;
    if host != RunHostKind::T3Thread {
        return Ok(());
    }
    admit_chat_ticket(
        database,
        &decision.provider,
        decision.model.as_deref(),
        decision.reasoning.as_deref(),
        decision.profile.as_deref(),
        decision.picked,
    )
    .await
    .map_err(|error| match error.code {
        LaunchAuthorityErrorCode::ChatProviderUnsupported => {
            unsupported(target, "chat_provider_unsupported", &error)
        }
        LaunchAuthorityErrorCode::ChatProfileUnsupported => {
            unsupported(target, "chat_profile_unsupported", &error)
        }
        _ => storage_refusal(target, error.to_string()),
    })?;
    chat_ticket_checkout(
        database,
        &decision.project_id,
        &decision.module_link.module_id,
        &decision.task_id,
    )
    .await
    .map(drop)
    .map_err(|error| match error.code {
        TerminalLaunchErrorCode::ChatFolderNotACheckout
        | TerminalLaunchErrorCode::UnusableFolder => refusal(
            target.to_owned(),
            error.code_str(),
            error.to_string(),
            Some("Run it in a terminal, or check out a branch in the module folder."),
            None,
        ),
        _ => storage_refusal(target, error.to_string()),
    })
}

fn unsupported(target: &str, code: &str, error: &LaunchAuthorityError) -> RunNowRefusal {
    refusal(
        target.to_owned(),
        code,
        error.to_string(),
        Some("Run it in a terminal."),
        None,
    )
}
