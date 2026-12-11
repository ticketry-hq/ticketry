//! Attachment downloads on the document protocol.
//!
//! `ticketrydoc://localhost/attachments/<attachment-id>`
//!
//! Bytes resolve through the attachment identity, so a registered local file
//! and a digest-backed replica from another Mac download the same way. Every
//! refusal is the document protocol's empty `404`.

use tauri::http::{Method, Response};
use tauri::{Manager, Runtime};

use crate::desktop::data_directory::DesktopDataDirectoryOwnership;
use crate::desktop::document_protocol::not_found;
use crate::desktop::launch_runtime::DesktopLaunchRuntime;

/// The attachment identity named by a request path, if it addresses one.
pub(super) fn attachment_target(path: &str) -> Option<&str> {
    path.strip_prefix("/attachments/")
}

/// Serve one attachment download. Only reads exist.
pub(super) async fn serve_attachment<R: Runtime>(
    application: &tauri::AppHandle<R>,
    method: &Method,
    id: &str,
) -> Response<Vec<u8>> {
    if method != Method::GET {
        return not_found();
    }
    let Some(runtime) = application.try_state::<DesktopLaunchRuntime>() else {
        return not_found();
    };
    let Some(ownership) = application.try_state::<DesktopDataDirectoryOwnership>() else {
        return not_found();
    };
    let Ok(database) = runtime.commands() else {
        return not_found();
    };
    let storage =
        ticketry_work_management::AttachmentStorage::new(ownership.data_directory.join("media"));
    let Ok(Some(asset)) =
        ticketry_work_management::read_attachment_content(database, &storage, id).await
    else {
        return not_found();
    };
    Response::builder()
        .header("Content-Type", "application/octet-stream")
        .header("Content-Disposition", asset.content_disposition())
        .header("Cache-Control", "no-store")
        .body(asset.bytes)
        .unwrap_or_else(|_| not_found())
}

#[cfg(test)]
mod tests {
    use super::attachment_target;

    #[test]
    fn only_the_attachments_path_names_an_attachment() {
        assert_eq!(attachment_target("/attachments/abc"), Some("abc"));
        assert_eq!(attachment_target("/doc-1/attachments/abc"), None);
        assert_eq!(attachment_target("/attachments"), None);
    }
}
