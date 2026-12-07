//! Turns off T3's restart continuation, so a sidecar crash never makes an
//! agent repeat work: `server.updateSettings` with
//! `{patch: {continueThreadsAfterServerUpdate: false}}`.
//!
//! The patch is minimal and nothing read back is ever written back: settings
//! reads blank sensitive values (protocol.md §4.6).

use serde_json::json;

use crate::rpc_connection::{RpcConnection, RpcError};

pub(crate) const UPDATE_SETTINGS: &str = "server.updateSettings";

pub(crate) async fn apply_host_settings(connection: &RpcConnection) -> Result<(), RpcError> {
    connection
        .call(
            UPDATE_SETTINGS,
            json!({"patch": {"continueThreadsAfterServerUpdate": false}}),
        )
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::BearerToken;
    use crate::test_support::FakeServer;

    const RECORDED: &str = include_str!(
        "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/0b.ndjson"
    );

    #[tokio::test]
    async fn the_patch_has_the_recorded_shape_and_only_one_key() {
        let server = FakeServer::start().await;
        let connection = RpcConnection::open(&server.origin(), &BearerToken::new("tok-1".into()))
            .await
            .unwrap();
        apply_host_settings(&connection).await.unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        let (tag, payload) = &requests[0];
        let recorded: serde_json::Value =
            serde_json::from_str(RECORDED.lines().nth(2).unwrap()).unwrap();
        assert_eq!(tag, recorded["frame"]["tag"].as_str().unwrap());
        assert!(recorded["frame"]["payload"]["patch"].is_object());
        assert_eq!(
            payload,
            &json!({"patch": {"continueThreadsAfterServerUpdate": false}})
        );
    }
}
