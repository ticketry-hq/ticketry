//! Reading one file of the paired Mac: a document's, or an attachment.

use reqwest::{header, Method, Url};

use crate::link_failure::LinkFailure;
use crate::mac_address::PHONE_LINK_BASE_PATH;
use crate::mac_client::MacClient;
use crate::paired_mac::PairedMac;

/// A file as the Mac served it.
pub(crate) struct MacFile {
    pub(crate) bytes: Vec<u8>,
    pub(crate) kind: String,
    /// The digest a Markdown document's save must name.
    pub(crate) etag: Option<String>,
}

impl MacClient {
    /// `path` is a document URL's, still percent-encoded as the page wrote it:
    /// `/<document-id>/<path in its folder>` or `/attachments/<id>`.
    pub(crate) async fn file(&self, mac: &PairedMac, path: &str) -> Result<MacFile, LinkFailure> {
        let route = if path.starts_with("/attachments/") {
            path.to_owned()
        } else {
            format!("/documents{path}")
        };
        if !reads_a_file(mac, &route) {
            return Err(LinkFailure::refused(
                "file_not_found",
                "Your Mac has no such file.",
            ));
        }
        let response = self.accepted(self.signed(mac, Method::GET, &route)).await?;
        let header = |name| Some(response.headers().get(name)?.to_str().ok()?.to_owned());
        let kind = header(header::CONTENT_TYPE);
        let etag = header(header::ETAG);
        let bytes = response
            .bytes()
            .await
            .map_err(|_| LinkFailure::unreachable())?;
        Ok(MacFile {
            bytes: bytes.into(),
            kind: kind.unwrap_or_else(|| "application/octet-stream".to_owned()),
            etag,
        })
    }
}

/// The page and every design name paths, so the finished URL is checked
/// rather than the text: `/doc/../../graphql` must not get through.
fn reads_a_file(mac: &PairedMac, route: &str) -> bool {
    let Ok(url) = Url::parse(&format!("{}{PHONE_LINK_BASE_PATH}{route}", mac.address)) else {
        return false;
    };
    let Some(path) = url.path().strip_prefix(PHONE_LINK_BASE_PATH) else {
        return false;
    };
    url.query().is_none()
        && ["/documents/", "/attachments/"].iter().any(|files| {
            path.strip_prefix(files)
                .is_some_and(|rest| !rest.is_empty())
        })
}
