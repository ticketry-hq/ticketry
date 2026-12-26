use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Json, Path, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use futures_util::StreamExt;
use serde::Deserialize;
use tauri_graphql::{TransportApi, TransportApiImpl};
use ticketry_launch::LaunchPathsService;
use ticketry_mcp::RunAuthority;
use ticketry_terminal::TerminalRuntimeAuthority;

#[path = "ticketry_graphql_adapter/mcp.rs"]
mod mcp;

#[path = "ticketry_graphql_adapter/hook_runner.rs"]
mod hook_runner;

#[path = "ticketry_graphql_adapter/terminal_ws.rs"]
mod terminal_ws;

#[path = "ticketry_graphql_adapter/viewer_session.rs"]
mod viewer_session;

#[path = "ticketry_graphql_adapter/planner.rs"]
mod planner;

#[path = "ticketry_graphql_adapter/recovery.rs"]
mod recovery;

#[path = "ticketry_graphql_adapter/runtime_configuration.rs"]
mod runtime_configuration;

#[path = "ticketry_graphql_adapter/agent_chat_dev.rs"]
mod agent_chat_dev;
#[path = "ticketry_graphql_adapter/chat_recovery.rs"]
mod chat_recovery;
#[path = "ticketry_graphql_adapter/phone_link.rs"]
mod phone_link;
#[path = "ticketry_graphql_adapter/run_item.rs"]
mod run_item;

#[derive(Clone)]
struct AdapterState {
    api: TransportApiImpl,
    documents: ticketry_documents::DocumentsService,
    database: sea_orm::DatabaseConnection,
    attachments: ticketry_work_management::AttachmentStorage,
    terminal: Arc<terminal_ws::TerminalBridge>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SubscriptionRequest {
    subscription_id: String,
    request: String,
}

fn publish_development_readiness(
    data_directory: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    ticketry_settings::publish_readiness(
        data_directory,
        &ticketry_settings::Slice2Readiness::complete(),
    )?;
    ticketry_runs::publish_readiness(data_directory, &ticketry_runs::Slice3Readiness::complete())?;
    ticketry_workspace_runtime::publish_readiness(
        data_directory,
        &ticketry_workspace_runtime::Slice4Readiness::complete(),
    )?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data_directory = std::env::var_os("MUXED_DATA_DIR")
        .map(PathBuf::from)
        .ok_or("MUXED_DATA_DIR is required")?;
    std::fs::create_dir_all(&data_directory)?;
    // The desktop shell's `configure_file_logging` wrapper is not reachable
    // from here, so the adapter opens the same process log directly.
    let log_path = std::env::var_os("MUXED_DEVELOPMENT_LOG_PATH").map(PathBuf::from);
    ticketry_diagnostics::configure_process_file_log(log_path.is_some(), &data_directory, log_path);
    let data_directory_guard =
        ticketry_data_directory::DataDirectoryGuard::acquire(&data_directory).map_err(|error| {
            format!(
                "could not own browser development data directory {}: {error}",
                data_directory.display()
            )
        })?;
    let api = TransportApiImpl::new();
    let adopted = ticketry_graphql_schema::adopt_worktracker_and_install(
        &data_directory.join("rust-core.sqlite3"),
        &data_directory,
        &api,
        ticketry_graphql_schema::InstallationOwnership::Owned,
    )
    .await
    .map_err(|error| error.message)?;

    // Browser GraphQL launches resolve agent-run launch material through the
    // same runtime authority the desktop shell configures, so hook spooling,
    // launch paths, and the run authority stay identical across runtimes.
    let hook_runner = hook_runner::HookRunnerResolver::from_environment().resolve()?;
    let database = adopted.runtime.commands().clone();
    let hook_spool_directory = ticketry_runs::ensure_hook_spool_directory(&data_directory)?;
    adopted
        .runtime
        .terminal_runtime()
        .configure(TerminalRuntimeAuthority {
            database: database.clone(),
            paths: LaunchPathsService::new(database.clone()),
            hook_runner: hook_runner.clone(),
            hook_spool_directory,
            mcp_data_directory: None,
            run_authority: RunAuthority::new(database.clone()),
            granted_operations: ticketry_mcp::allowed_provider_operations(),
        });

    let (planner, mut planner_failures) = planner::start(api.clone()).await?;
    match planner.endpoint() {
        Some(endpoint) => eprintln!("Ticketry planner listening on {}", endpoint.graphql_url),
        None => eprintln!(
            "Ticketry planner not started: the {} edition has no sprint planning",
            ticketry_edition::EDITION.name()
        ),
    }
    // MCP's launch service shares the slot the chat host recovery installs
    // into, so `terminate_current_run` reaches it.
    let terminal_launch = adopted.runtime.terminal_launch_service();
    let mcp_runtime = mcp::start(
        &data_directory,
        &data_directory_guard,
        terminal_launch,
        adopted.runtime.instant_run_ticket_titles().clone(),
    )
    .await?;
    eprintln!(
        "Ticketry WorkTracker MCP listening on {}",
        mcp_runtime.socket_path().display()
    );
    adopted
        .runtime
        .terminal_runtime()
        .replace_mcp_authority(data_directory.clone(), mcp_runtime.authority())?;

    // Chat ticket runs get grants this adapter's MCP listener knows.
    let ticket_authority = ticketry_chat_host::TicketRunAuthority {
        run_authority: mcp_runtime.authority(),
        operations: ticketry_mcp::allowed_provider_operations(),
        hook_runner,
        data_directory: data_directory.clone(),
    };
    let recovery = recovery::RecoveryRuntimes::start(
        &adopted.runtime,
        &data_directory,
        chat_recovery::chat_host_requested_by_environment(),
        Some(ticket_authority),
    )
    .await?;
    publish_development_readiness(&data_directory)?;
    let attachments =
        ticketry_work_management::AttachmentStorage::new(data_directory.join("media"));
    // After the chat host, so a phone's first call can already reach it.
    let phone_link = phone_link::start(
        &data_directory,
        ticketry_phone_link::PhoneLinkHost {
            api: api.clone(),
            database: database.clone(),
            terminal_launch: adopted.runtime.terminal_launch_service(),
            cleanup: ticketry_terminal::TerminalCleanupService::with_tmux(database.clone()),
            documents: adopted.runtime.documents().clone(),
            attachments: attachments.clone(),
        },
    )
    .await?;

    let port = std::env::var("TICKETRY_GRAPHQL_ADAPTER_PORT")
        .unwrap_or_else(|_| "8790".to_owned())
        .parse::<u16>()?;
    let listener =
        tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    let state = AdapterState {
        api,
        documents: adopted.runtime.documents().clone(),
        database: database.clone(),
        attachments,
        terminal: Arc::new(terminal_ws::TerminalBridge::new(
            adopted.runtime.viewer_ownership().clone(),
        )),
    };
    let chat_host = adopted.runtime.chat_host_slot();
    let run_item = run_item::RunItemRoute {
        database: database.clone(),
        terminal_launch: adopted.runtime.terminal_launch_service(),
        cleanup: ticketry_terminal::TerminalCleanupService::with_tmux(database.clone()),
    };
    let app = Router::new()
        .route("/graphql", post(execute))
        .merge(runtime_configuration::routes(Arc::new(move || {
            chat_host.host().is_some()
        })))
        .merge(run_item::routes(run_item))
        .merge(agent_chat_dev::routes())
        .route("/graphql/subscribe", post(subscribe))
        .route("/documents/{document_id}/{*asset_path}", get(document))
        .route("/ws/terminal", get(terminal_socket))
        .with_state(state);
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let result = planner::serve(
        planner,
        mcp::serve(listener, app, mcp_runtime, async move {
            tokio::select! {
                _ = interrupt.recv() => {},
                _ = terminate.recv() => {},
                failure = planner_failures.failed() => {
                    if let Some(message) = failure {
                        eprintln!("{message}");
                    }
                },
            }
        }),
    )
    .await;
    if let Some(link) = phone_link {
        link.shutdown().await;
    }
    recovery.shutdown().await;
    result?;
    Ok(())
}

async fn terminal_socket(
    State(state): State<AdapterState>,
    headers: axum::http::HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> impl IntoResponse {
    // Before any upgrade, enforce the documented loopback boundary. There is
    // deliberately no wildcard CORS: a cross-origin page can never attach to
    // this machine's terminals.
    if let Err(reason) = local_request_gate(&headers) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    upgrade
        .on_upgrade(move |socket| {
            let terminal = state.terminal.clone();
            async move { terminal.accept(socket).await }
        })
        .into_response()
}

async fn subscribe(
    State(state): State<AdapterState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SubscriptionRequest>,
) -> Response {
    if let Err(reason) = local_request_gate(&headers) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    if !tauri_graphql::valid_subscription_id(&request.subscription_id) {
        return (
            StatusCode::BAD_REQUEST,
            "The subscription id must use 1-128 ASCII letters, digits, hyphens, or underscores.",
        )
            .into_response();
    }
    let stream = match state.api.graphql_subscription_stream(&request.request) {
        Ok(stream) => stream,
        Err(response) => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                response,
            )
                .into_response();
        }
    };
    let body =
        Body::from_stream(stream.map(|frame| Ok::<_, Infallible>(format!("data: {frame}\n\n"))));
    let mut response = Response::new(body);
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn execute(
    State(state): State<AdapterState>,
    headers: axum::http::HeaderMap,
    request: String,
) -> Response {
    if let Err(reason) = local_request_gate(&headers) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    (
        [(header::CONTENT_TYPE, "application/json")],
        state.api.graphql_execute(request).await,
    )
        .into_response()
}

fn local_request_gate(headers: &axum::http::HeaderMap) -> Result<(), &'static str> {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    terminal_ws::loopback_gate(host, origin)
}

async fn document(
    State(state): State<AdapterState>,
    Path((document_id, asset_path)): Path<(String, String)>,
) -> Response {
    if document_id == "attachments" {
        return attachment(&state, &asset_path).await;
    }
    let Ok(Some(asset)) = state.documents.read_asset(&document_id, &asset_path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = Response::new(Body::from(asset.bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(asset.media_type),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(etag) = asset
        .etag
        .and_then(|value| HeaderValue::from_str(&value).ok())
    {
        response.headers_mut().insert(header::ETAG, etag);
    }
    response
}

async fn attachment(state: &AdapterState, id: &str) -> Response {
    let Ok(Some(asset)) =
        ticketry_work_management::read_attachment_content(&state.database, &state.attachments, id)
            .await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let disposition = HeaderValue::from_str(&asset.content_disposition())
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    let mut response = Response::new(Body::from(asset.bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response
        .headers_mut()
        .insert(header::CONTENT_DISPOSITION, disposition);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use axum::http::{header, HeaderMap, HeaderValue};

    use super::{local_request_gate, publish_development_readiness};

    #[test]
    fn browser_adapter_opens_every_composed_runtime_gate() {
        let directory = tempfile::tempdir().expect("create adapter data directory");

        publish_development_readiness(directory.path()).expect("publish development readiness");

        assert!(ticketry_settings::published_readiness_is_complete(
            directory.path(),
        ));
        assert!(ticketry_runs::published_readiness_is_complete(
            directory.path()
        ));
        assert!(ticketry_workspace_runtime::published_readiness_is_complete(
            directory.path()
        ));
    }

    #[test]
    fn graphql_control_requests_reject_non_loopback_browser_origins() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8790"));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://malicious.example"),
        );
        assert!(local_request_gate(&headers).is_err());

        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://localhost:5174"),
        );
        assert_eq!(local_request_gate(&headers), Ok(()));
    }
}
