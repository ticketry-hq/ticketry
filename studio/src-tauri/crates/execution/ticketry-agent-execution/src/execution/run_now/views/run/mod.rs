#![allow(non_snake_case)]

//! The authored Run Now operation.
//!
//! Run Now is not model CRUD. It binds eligibility, a workflow transition,
//! durable launch preparation, and recovery to one request identity. Returning
//! refusals as data keeps committed-state reconciliation and remedies available
//! to Studio instead of collapsing them into transport errors.

use seaography::{
    async_graphql::{Context, Error, ErrorExtensions, Result},
    CustomFields, CustomOutputType,
};

use ticketry_runs::RunHostKind;

use crate::execution::run_now::{
    RunNowCaller, RunNowIssueType, RunNowRefusal, RunNowRequest, RunNowRun, RunNowService,
    RunNowState, RunNowSuccess,
};

#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct RunNowStatePayload {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct RunNowIssueTypePayload {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct RunNowRunPayload {
    pub target_id: String,
    pub agent: String,
    pub agent_run_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, CustomOutputType)]
pub struct RunNowPayload {
    pub target_id: String,
    pub code: String,
    pub detail: String,
    pub remedy: Option<String>,
    pub committed_state: Option<RunNowStatePayload>,
    pub committed_issue_type: Option<RunNowIssueTypePayload>,
    pub run: Option<RunNowRunPayload>,
}

impl From<RunNowState> for RunNowStatePayload {
    fn from(value: RunNowState) -> Self {
        Self {
            id: value.id,
            name: value.name,
        }
    }
}

impl From<RunNowIssueType> for RunNowIssueTypePayload {
    fn from(value: RunNowIssueType) -> Self {
        Self {
            id: value.id,
            name: value.name,
        }
    }
}

impl From<RunNowRun> for RunNowRunPayload {
    fn from(value: RunNowRun) -> Self {
        Self {
            target_id: value.target_id,
            agent: value.agent,
            agent_run_id: value.agent_run_id,
        }
    }
}

impl From<RunNowSuccess> for RunNowPayload {
    fn from(value: RunNowSuccess) -> Self {
        Self {
            target_id: value.target_id,
            code: value.code,
            detail: value.detail,
            remedy: value.remedy,
            committed_state: Some(value.committed_state.into()),
            committed_issue_type: Some(value.committed_issue_type.into()),
            run: Some(value.run.into()),
        }
    }
}

impl From<RunNowRefusal> for RunNowPayload {
    fn from(value: RunNowRefusal) -> Self {
        Self {
            target_id: value.target_id,
            code: value.code,
            detail: value.detail,
            remedy: value.remedy,
            committed_state: value.committed_state.map(Into::into),
            committed_issue_type: value.committed_issue_type.map(Into::into),
            run: value.run.map(Into::into),
        }
    }
}

struct RunNowView;

#[CustomFields]
impl RunNowView {
    async fn run_now(
        ctx: &Context<'_>,
        id_or_key: String,
        request_identity: String,
        host: Option<String>,
        chat_environment_id: Option<String>,
    ) -> Result<RunNowPayload> {
        // A person's per-run host; omitted, Rust resolves the default.
        let host = match host.as_deref().map(RunHostKind::parse) {
            None => None,
            Some(Some(host)) => Some(host),
            Some(None) => return Ok(host_invalid(id_or_key)),
        };
        let result = service(ctx)?
            .execute(RunNowRequest {
                chat_environment_id,
                id_or_key,
                request_identity,
                caller: RunNowCaller::Human,
                host,
            })
            .await;
        Ok(match result {
            Ok(success) => success.into(),
            Err(refusal) => refusal.into(),
        })
    }
}

fn host_invalid(target_id: String) -> RunNowPayload {
    RunNowPayload {
        target_id,
        code: "run_now_host_invalid".to_owned(),
        detail: "Run Now runs in 'terminal' or 't3_thread'.".to_owned(),
        remedy: None,
        committed_state: None,
        committed_issue_type: None,
        run: None,
    }
}

pub(super) fn register(builder: &mut seaography::Builder) {
    builder.register_custom_output::<RunNowStatePayload>();
    builder.register_custom_output::<RunNowIssueTypePayload>();
    builder.register_custom_output::<RunNowRunPayload>();
    builder.register_custom_output::<RunNowPayload>();
    builder.register_custom_mutation::<RunNowView>();
}

fn service<'a>(ctx: &'a Context<'a>) -> Result<&'a RunNowService> {
    ctx.data::<RunNowService>().map_err(|_| {
        Error::new("Run Now is unavailable.")
            .extend_with(|_, extension| extension.set("code", "run_now_unavailable"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_keeps_remedy_and_committed_result_without_a_run() {
        let payload = RunNowPayload::from(RunNowRefusal {
            target_id: "task-1".into(),
            code: "launch_unavailable".into(),
            detail: "Launch will be retried.".into(),
            remedy: Some("Wait for recovery.".into()),
            committed_state: Some(RunNowState {
                id: "implement".into(),
                name: "Implement".into(),
            }),
            committed_issue_type: Some(RunNowIssueType {
                id: "implementation".into(),
                name: "Implementation".into(),
            }),
            run: None,
        });
        assert_eq!(payload.committed_state.unwrap().name, "Implement");
        assert_eq!(payload.committed_issue_type.unwrap().name, "Implementation");
        assert_eq!(payload.remedy.as_deref(), Some("Wait for recovery."));
        assert!(payload.run.is_none());
    }

    #[test]
    fn an_unknown_host_is_refused_before_anything_runs() {
        let payload = host_invalid("CODING-1".into());
        assert_eq!(payload.code, "run_now_host_invalid");
        assert!(payload.committed_state.is_none());
    }
}
