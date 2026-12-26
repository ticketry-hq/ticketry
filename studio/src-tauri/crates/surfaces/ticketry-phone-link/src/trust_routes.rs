//! Letting the turned-on agents work in a ticket's worktree.
//!
//! The person confirms on the phone that they trust the new folder. An agent
//! asks for that exact folder before it starts there, so the same trust is
//! written here as Ticketry's own window writes. The phone names a ticket and
//! never a folder: which one it is, Ticketry says itself.

use std::path::{Path, PathBuf};

use axum::{
    extract::{Path as RoutePath, State},
    Json,
};
use serde::Serialize;
use serde_json::{json, Value};
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_provider::{
    provider_contract, DirectoryTrustContext, DirectoryTrustInspection, DirectoryTrustPreparation,
    Provider,
};
use ticketry_settings::ProviderCatalogService;
use ticketry_tool_discovery::{discover_tool, SupportedTool};

use crate::{
    refusal::Refusal,
    routes::{checked_id, to_its_end, LinkState},
};

const WORKTREE: &str =
    "query($ticket:String!){worktree_status(task_id:$ticket){kind path checkout_present}}";

/// One agent that still may not work there. `denied` is the person's own
/// earlier no, which only the agent's settings on the Mac can take back.
#[derive(Debug, Eq, PartialEq, Serialize)]
struct Untrusted {
    provider: &'static str,
    denied: bool,
    message: String,
}

pub(crate) async fn trust(
    State(link): State<LinkState>,
    RoutePath(ticket_id): RoutePath<String>,
) -> Result<Json<Value>, Refusal> {
    checked_id(&ticket_id, "ticket")?;
    let untrusted = to_its_end(async move {
        let host = &link.shared.host;
        let folder = worktree_of(&host.api, &ticket_id).await?;
        let providers = ProviderCatalogService::new(host.database.clone())
            .load()
            .await
            .map_err(|error| Refusal::refused(error.code(), error.to_string()))?
            .providers;
        // Reads and writes the agents' own files, and asks Claude its version.
        tokio::task::spawn_blocking(move || {
            providers
                .iter()
                .filter_map(|provider| Provider::from_slug(&provider.slug))
                // It has no folder trust, and nothing asks for it.
                .filter(|provider| *provider != Provider::Agy)
                .filter_map(|provider| trust_folder(provider, &folder))
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|error| Refusal::refused("internal", error.to_string()))
    })
    .await?;
    Ok(Json(json!({ "untrusted": untrusted })))
}

async fn worktree_of(api: &TransportApiImpl, ticket_id: &str) -> Result<PathBuf, Refusal> {
    let request = json!({ "query": WORKTREE, "variables": { "ticket": ticket_id } });
    let answer = api.clone().graphql_execute(request.to_string()).await;
    let answer: Value = serde_json::from_str(&answer)
        .map_err(|error| Refusal::refused("internal", error.to_string()))?;
    if let Some(error) = answer["errors"].get(0) {
        return Err(Refusal::refused(
            error["extensions"]["code"]
                .as_str()
                .unwrap_or("worktree_status_unavailable"),
            error["message"].as_str().unwrap_or_default(),
        ));
    }
    let worktree = &answer["data"]["worktree_status"];
    match worktree["path"].as_str() {
        Some(path) if worktree["checkout_present"] == true => Ok(path.into()),
        _ => Err(Refusal::refused(
            "worktree_not_found",
            "This ticket has no worktree.",
        )),
    }
}

/// None once `provider` may work in `folder`.
fn trust_folder(provider: Provider, folder: &Path) -> Option<Untrusted> {
    let contract = provider_contract(provider);
    let executable = (provider == Provider::Claude)
        .then(|| discover_tool(SupportedTool::Claude))
        .and_then(|found| found.path.map(PathBuf::from));
    let context = DirectoryTrustContext {
        directory: folder,
        trust_file: None,
        executable: executable.as_deref(),
    };
    let outcome = match contract.inspect_directory_trust(context) {
        DirectoryTrustInspection::ApprovalRequired(approval) => {
            contract.prepare_directory_trust(context, Some(&approval))
        }
        DirectoryTrustInspection::Trusted => DirectoryTrustPreparation::AlreadyTrusted,
        DirectoryTrustInspection::Denied => DirectoryTrustPreparation::Denied,
        DirectoryTrustInspection::Unsupported => DirectoryTrustPreparation::Unsupported,
        DirectoryTrustInspection::Failed(failure) => DirectoryTrustPreparation::Failed(failure),
    };
    let (denied, message) = match outcome {
        DirectoryTrustPreparation::Prepared | DirectoryTrustPreparation::AlreadyTrusted => {
            return None
        }
        DirectoryTrustPreparation::Denied => {
            (true, "It is set not to trust this folder.".to_owned())
        }
        DirectoryTrustPreparation::Unsupported => {
            (false, "It cannot remember a trusted folder.".to_owned())
        }
        DirectoryTrustPreparation::ApprovalRequired => {
            (false, "Its settings changed meanwhile.".to_owned())
        }
        DirectoryTrustPreparation::Failed(failure) => (false, failure.message),
    };
    Some(Untrusted {
        provider: provider.slug(),
        denied,
        message,
    })
}
