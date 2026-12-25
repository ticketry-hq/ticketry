//! The document scheme of the Mac's own window, served from the paired Mac.
//!
//! `ticketrydoc://localhost/<document-id>/<path in its folder>`
//! `ticketrydoc://localhost/attachments/<attachment-id>`
//!
//! A frame needs an address and cannot send a sign-in. So the page only names
//! a file; Rust signs the request and hands back the bytes, and nothing the
//! page or a design can read says who asked or where the Mac is.

use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::link_failure::{LinkFailure, LinkFailureCode};
use crate::mac_files::MacFile;
use crate::phone_session::PhoneSession;

pub(crate) const DOCUMENT_SCHEME: &str = "ticketrydoc";

pub(crate) fn serve_document_request<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        responder.respond(match app.try_state::<PhoneSession>() {
            Some(session) => respond(&session, request.method(), request.uri().path()).await,
            None => without_a_body(StatusCode::NOT_FOUND),
        });
    });
}

pub(crate) async fn respond(
    session: &PhoneSession,
    method: &Method,
    path: &str,
) -> Response<Vec<u8>> {
    if method != Method::GET {
        return without_a_body(StatusCode::NOT_FOUND);
    }
    match session.file(path).await {
        Ok(file) => served(file),
        Err(failure) => without_a_body(status(&failure)),
    }
}

/// The page tells a file that is gone from a Mac that did not answer.
fn status(failure: &LinkFailure) -> StatusCode {
    match failure.code {
        LinkFailureCode::Unreachable => StatusCode::GATEWAY_TIMEOUT,
        LinkFailureCode::Removed => StatusCode::UNAUTHORIZED,
        LinkFailureCode::NeedsUpdate => StatusCode::UPGRADE_REQUIRED,
        LinkFailureCode::CodeRefused | LinkFailureCode::Refused => StatusCode::NOT_FOUND,
    }
}

fn served(file: MacFile) -> Response<Vec<u8>> {
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, file.kind)
        // The page and this scheme are separate origins, and a design's frame
        // has none: its modules and data need this to load.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "ETag")
        .header(header::CACHE_CONTROL, "no-store")
        // A design runs apart from the app even if it is opened by itself.
        .header(header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if let Some(etag) = file.etag {
        response = response.header(header::ETAG, etag);
    }
    response
        .body(file.bytes)
        .unwrap_or_else(|_| without_a_body(StatusCode::NOT_FOUND))
}

fn without_a_body(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    response
}
