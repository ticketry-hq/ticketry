//! A connection that may read and change T3's server settings (D-3): run
//! servers are registered, removed and reconciled with the providers:manage
//! bearer, never with the orchestration session, which T3 refuses for
//! `server.updateSettings`. `server.getSettings` needs `orchestration:read`,
//! so the session holds that too (G1 live run, 2026-12-08).
//!
//! On a supervised host each use issues a 10-minute settings session through
//! the supervisor's ledger and revokes it on [`SettingsConnection::close`].
//! On the user's own server the root sign-in already holds those scopes, so
//! no session is issued; a refusal of it is reported to the attached host.
//! The attached host never changes `continueThreadsAfterServerUpdate`, a
//! setting of the user's whole server (plan D12).
//! A caller cancelled before closing leaves the id in the ledger, which the
//! supervisor revokes with the watch's other sessions.

use std::sync::Arc;

use crate::auth_session::Scopes;
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::host_access::HostAccess;
use crate::rpc_connection::RpcConnection;
use crate::supervisor::ChatHostSupervisor;

/// An open settings connection and the session it holds, if any.
pub(crate) struct SettingsConnection {
    pub(crate) connection: RpcConnection,
    session: Option<(Arc<ChatHostSupervisor>, String)>,
}

impl SettingsConnection {
    /// Revokes the settings session. The connection is dropped first.
    pub(crate) async fn close(self) {
        let Self {
            connection,
            session,
        } = self;
        drop(connection);
        if let Some((supervisor, session_id)) = session {
            supervisor.revoke_session(&session_id).await;
        }
    }
}

impl HostAccess {
    /// A settings connection to `endpoint`. A unit-test host has one
    /// session for every scope and reuses the endpoint's bearer.
    pub(crate) async fn settings_connection(
        &self,
        endpoint: &SupervisedEndpoint,
    ) -> Result<SettingsConnection, String> {
        match self {
            Self::Supervised(supervisor) => {
                let session = supervisor
                    .issue_session(Scopes::RUN_SERVERS)
                    .await
                    .map_err(|error| error.to_string())?;
                match RpcConnection::open(endpoint.origin(), &session.token).await {
                    Ok(connection) => Ok(SettingsConnection {
                        connection,
                        session: Some((supervisor.clone(), session.session_id)),
                    }),
                    Err(error) => {
                        supervisor.revoke_session(&session.session_id).await;
                        Err(error.to_string())
                    }
                }
            }
            Self::Attached(_) => {
                self.open_connection(endpoint)
                    .await
                    .map(|connection| SettingsConnection {
                        connection,
                        session: None,
                    })
                    .map_err(|error| error.to_string())
            }
            #[cfg(test)]
            Self::Fixed(_) => RpcConnection::open(endpoint.origin(), &endpoint.bearer_token())
                .await
                .map(|connection| SettingsConnection {
                    connection,
                    session: None,
                })
                .map_err(|error| error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::host_status::ChatHostStatus;
    use crate::test_support::{FakeServer, FakeT3};

    const SETTINGS_SCOPES: &str =
        "--scope orchestration:read --scope settings:write --scope providers:manage";

    fn settings_issues(fake: &FakeT3) -> usize {
        fake.invocations()
            .iter()
            .filter(|line| line.contains(SETTINGS_SCOPES))
            .count()
    }

    #[tokio::test]
    async fn a_supervised_settings_connection_holds_its_own_settings_session_until_closed() {
        let server = FakeServer::start().await;
        let fake = FakeT3::new();
        let supervisor = ChatHostSupervisor::start(fake.config(server.port()));
        let mut status = supervisor.subscribe_status();
        tokio::time::timeout(
            Duration::from_secs(10),
            status.wait_for(|status| *status == ChatHostStatus::Ready),
        )
        .await
        .expect("the fake host reaches Ready")
        .unwrap();
        let endpoint = supervisor.endpoint().expect("an endpoint while Ready");
        let before = settings_issues(&fake);

        let access = HostAccess::Supervised(supervisor.clone());
        let settings = access.settings_connection(&endpoint).await.unwrap();
        assert_eq!(settings_issues(&fake), before + 1, "a settings session");
        let (_, session_id) = settings.session.as_ref().unwrap().clone();
        settings.close().await;

        assert!(fake
            .invocations()
            .iter()
            .any(|line| line.starts_with(&format!("auth session revoke {session_id}"))));
        supervisor.shutdown().await;
    }
}
