//! Each Board Mac reports its own side of a T3 Code link: whether its link
//! back to the asking Mac has full access, and whether its Preview tunnel is
//! on. Settings shows those facts per Mac and never claims a fact the other
//! Mac did not report.

use std::{io, path::Path, time::Duration};

use serde::{Deserialize, Serialize};
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::{AttachedHost, LinkedPeerError};

use super::board_commands::{BoardCommand, BoardCommandOutcome};

/// Settings waits this long for one Mac before showing it as not checked.
const ASK_TIMEOUT: Duration = Duration::from_secs(10);

/// What a peer's own T3 Code reports about reaching the asking Mac.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) struct PeerLinkView {
    /// Access of the peer's link to the asking Mac; absent when the peer's
    /// T3 Code lists no such link.
    pub(super) link_back: Option<String>,
    /// The peer's T3 Code Preview tunnel switch, when T3 Code reports it.
    pub(super) preview_tunnel_enabled: Option<bool>,
}

/// The result of asking one linked Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PeerReport {
    Answered(PeerLinkView),
    /// The peer's T3 Code refused the Preview tunnel this Mac dials through.
    PreviewDisabled,
    NotChecked,
}

impl PeerReport {
    /// The peer's missing items and whether every peer-side fact was read.
    pub(super) fn missing(&self) -> (Vec<&'static str>, bool) {
        match self {
            Self::Answered(view) => {
                let mut missing = Vec::new();
                if view.link_back.as_deref() != Some("full-access") {
                    missing.push("inbound-full-access");
                }
                if view.preview_tunnel_enabled == Some(false) {
                    missing.push("preview-tunnel");
                }
                (missing, view.preview_tunnel_enabled.is_some())
            }
            Self::PreviewDisabled => (vec!["preview-tunnel"], false),
            Self::NotChecked => (Vec::new(), false),
        }
    }
}

/// Answer an active peer from this Mac's own T3 Code.
pub(super) async fn answer(
    host: &AttachedHost,
    data_directory: &Path,
    local_mac: &str,
    peer: &str,
) -> Result<PeerLinkView, LinkedPeerError> {
    let environment = EstablishedPair::peer_environment(data_directory, local_mac, peer)
        .ok()
        .flatten()
        .ok_or(LinkedPeerError::EnvironmentMismatch)?;
    let (links, readiness) =
        futures_util::future::try_join(host.linked_peers(), host.linked_peer_readiness()).await?;
    Ok(PeerLinkView {
        link_back: links
            .into_iter()
            .find(|link| link.environment_id == environment)
            .map(|link| link.access),
        preview_tunnel_enabled: readiness.preview_tunnel_enabled,
    })
}

/// Ask an enrolled peer over the authenticated Board command link. Any
/// failure, refusal, timeout or older peer leaves the Mac not checked.
pub(super) async fn ask(
    host: &AttachedHost,
    local_environment: &str,
    data_directory: &Path,
    local_mac: &str,
    peer: &str,
) -> PeerReport {
    let asked = async {
        let connection = super::board_transport::dial_command(
            host,
            local_environment,
            data_directory,
            local_mac,
            peer,
        )
        .await?;
        connection
            .request::<_, BoardCommandOutcome>(&BoardCommand::ReadLinkView)
            .await
    };
    match tokio::time::timeout(ASK_TIMEOUT, asked).await {
        Ok(Ok(BoardCommandOutcome::LinkView(view))) => PeerReport::Answered(view),
        Ok(Err(error)) if preview_disabled(&error) => PeerReport::PreviewDisabled,
        _ => PeerReport::NotChecked,
    }
}

fn preview_disabled(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|source| source.downcast_ref::<LinkedPeerError>())
        == Some(&LinkedPeerError::PreviewDisabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    fn view(link_back: Option<&str>, preview: Option<bool>) -> PeerReport {
        PeerReport::Answered(PeerLinkView {
            link_back: link_back.map(Into::into),
            preview_tunnel_enabled: preview,
        })
    }

    #[test]
    fn a_full_access_link_back_and_an_open_tunnel_need_nothing() {
        assert_eq!(
            view(Some("full-access"), Some(true)).missing(),
            (vec![], true)
        );
    }

    #[test]
    fn the_peer_names_its_link_back_and_tunnel_when_either_is_missing() {
        assert_eq!(
            view(Some("auto"), Some(false)).missing(),
            (vec!["inbound-full-access", "preview-tunnel"], true)
        );
        assert_eq!(
            view(None, Some(true)).missing(),
            (vec!["inbound-full-access"], true)
        );
    }

    #[test]
    fn an_unreported_tunnel_switch_is_not_claimed_ready() {
        assert_eq!(view(Some("full-access"), None).missing(), (vec![], false));
    }

    #[test]
    fn a_refused_tunnel_or_silent_peer_is_not_checked() {
        assert_eq!(
            PeerReport::PreviewDisabled.missing(),
            (vec!["preview-tunnel"], false)
        );
        assert_eq!(PeerReport::NotChecked.missing(), (vec![], false));
    }

    #[test]
    fn a_dial_refused_by_the_peer_tunnel_is_recognised() {
        let refused = io::Error::new(
            io::ErrorKind::PermissionDenied,
            LinkedPeerError::PreviewDisabled,
        );
        assert!(preview_disabled(&refused));
        assert!(!preview_disabled(&io::Error::other(
            LinkedPeerError::Unreachable
        )));
        assert!(!preview_disabled(&io::Error::from(io::ErrorKind::TimedOut)));
    }

    #[test]
    fn the_question_and_answer_are_named_on_the_wire() {
        assert_eq!(
            to_value(BoardCommand::ReadLinkView).unwrap(),
            json!({ "operation": "read_link_view" })
        );
        let answer = BoardCommandOutcome::LinkView(PeerLinkView {
            link_back: Some("full-access".into()),
            preview_tunnel_enabled: Some(false),
        });
        assert_eq!(
            to_value(answer).unwrap(),
            json!({
                "kind": "link_view",
                "result": { "linkBack": "full-access", "previewTunnelEnabled": false }
            })
        );
    }

    #[test]
    fn the_answering_mac_decodes_the_question_and_the_asker_decodes_the_answer() {
        assert!(matches!(
            from_value(json!({ "operation": "read_link_view" })).unwrap(),
            BoardCommand::ReadLinkView
        ));
        let decoded: BoardCommandOutcome = from_value(json!({
            "kind": "link_view",
            "result": { "linkBack": null, "previewTunnelEnabled": true }
        }))
        .unwrap();
        let BoardCommandOutcome::LinkView(view) = decoded else {
            panic!("expected a link view");
        };
        assert_eq!(
            view,
            PeerLinkView {
                link_back: None,
                preview_tunnel_enabled: Some(true),
            }
        );
    }
}
