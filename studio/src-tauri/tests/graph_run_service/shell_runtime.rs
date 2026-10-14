//! Disposable provider boundary backed by an actual owned tmux session.
use super::*;
use std::collections::BTreeMap;
use ticketry_terminal::{
    ApprovedArgv, CreateSession, PersistedSessionName, TerminalGeometry, TerminalRuntimeIdentity,
    TmuxAdapter, TmuxRuntimeObservation,
};
use ticketry_tool_discovery::SupportedTool;

pub struct ReceiverRuntime(pub DatabaseConnection);

#[async_trait]
impl TerminalLaunchRuntime for ReceiverRuntime {
    async fn observe(&self, run_id: &str) -> TerminalRuntimeObservation {
        let namespace = ticketry_terminal::current_runtime_namespace().unwrap();
        let identity = TerminalRuntimeIdentity::new(run_id, &namespace).unwrap();
        match TmuxAdapter::discover().unwrap().observe(&identity) {
            TmuxRuntimeObservation::Running => {
                TerminalRuntimeObservation::Running(VerifiedTerminalRuntime {
                    tmux_session_name: PersistedSessionName::for_identity(&identity).into_string(),
                    runtime_namespace: namespace,
                })
            }
            _ => TerminalRuntimeObservation::Missing,
        }
    }

    async fn materialize_and_create(
        &self,
        material: &launch_material::Model,
        checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        let cwd = agent_run::Entity::find_by_id(&material.agent_run_id)
            .one(&self.0)
            .await
            .unwrap()
            .unwrap()
            .cwd
            .unwrap();
        let identity = TerminalRuntimeIdentity::new(
            &material.agent_run_id,
            &ticketry_terminal::current_runtime_namespace().unwrap(),
        )
        .unwrap();
        TmuxAdapter::discover()
            .unwrap()
            .create(&CreateSession {
                identity,
                geometry: TerminalGeometry::new(120, 40).unwrap(),
                command: ApprovedArgv::for_tool(
                    SupportedTool::Codex,
                    Vec::<String>::new(),
                    cwd.into(),
                    BTreeMap::new(),
                )
                .unwrap(),
            })
            .unwrap();
        checkpoint
            .checkpoint(TerminalLaunchBoundary::TmuxCreated)
            .await?;
        checkpoint
            .checkpoint(TerminalLaunchBoundary::OwnershipMetadataWritten)
            .await
    }
}
