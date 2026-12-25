//! The files a paired phone may read: one inside a registered document's
//! folder, and one attachment.
//!
//! Every byte comes through the same boundary as the desktop's document
//! scheme. An unknown document, a path that leaves the folder, an unsupported
//! kind of file and an absent one are all the same refusal, and none of them
//! names a place on this Mac. There is no write.

use std::path::Path as FilePath;

use axum::{
    extract::{Path, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use ticketry_documents::{media_type, DocumentAsset};

use crate::{refusal::Refusal, routes::LinkState};

/// Opened anywhere, even by itself, a design runs apart from the app that
/// shows it.
const APART: &str = "sandbox allow-scripts";

pub(crate) async fn document(
    State(link): State<LinkState>,
    Path((document_id, asset_path)): Path<(String, String)>,
) -> Result<Response, Refusal> {
    let read = link
        .shared
        .host
        .documents
        .read_asset(&document_id, &asset_path);
    let DocumentAsset {
        bytes,
        media_type,
        etag,
    } = read.await.ok().flatten().ok_or_else(no_such_file)?;
    let mut response = file(bytes, HeaderValue::from_static(media_type));
    if let Some(etag) = etag.and_then(|etag| HeaderValue::from_str(&etag).ok()) {
        response.headers_mut().insert(header::ETAG, etag);
    }
    Ok(response)
}

/// Tells the kinds a document may be by their name; any other attachment is
/// plain bytes, as on the desktop.
pub(crate) async fn attachment(
    State(link): State<LinkState>,
    Path(id): Path<String>,
) -> Result<Response, Refusal> {
    let host = &link.shared.host;
    let read =
        ticketry_work_management::read_attachment_content(&host.database, &host.attachments, &id);
    let content = read.await.ok().flatten().ok_or_else(no_such_file)?;
    let kind = media_type(FilePath::new(&content.filename));
    let kind = kind.unwrap_or("application/octet-stream");
    Ok(file(content.bytes, HeaderValue::from_static(kind)))
}

fn file(bytes: Vec<u8>, kind: HeaderValue) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(APART),
            ),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        bytes,
    )
        .into_response()
}

fn no_such_file() -> Refusal {
    Refusal::new(
        StatusCode::NOT_FOUND,
        "file_not_found",
        "This Mac has no such file.",
    )
}
