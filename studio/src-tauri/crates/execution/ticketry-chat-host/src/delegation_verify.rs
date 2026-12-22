//! Waits, within a budget, for T3 to show a delegation's child thread and
//! checks it against the parent ([`crate::delegation_projection`]). Both
//! threads are read through their encoded routes. Nothing is opened or
//! bound here.

use std::time::{Duration, Instant};

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::delegation_commands::DelegatedTask;
use crate::delegation_projection::{sight_task, verify_child, TaskSighting, VerifiedChild};
use crate::thread_projection::{read_projection_value, RawProjection};

const POLL: Duration = Duration::from_millis(200);

/// What the projections showed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verification {
    Verified(VerifiedChild),
    /// Not shown in time; the delegated task id once the parent names it.
    Pending(Option<String>),
    /// A projection disagrees with the request.
    Contradicted(String),
}

pub(crate) async fn verify_delegation(
    endpoint: &SupervisedEndpoint,
    task: &DelegatedTask,
    budget: Duration,
) -> Verification {
    let deadline = Instant::now() + budget;
    let bearer = endpoint.bearer_token();
    let read = |thread_id: String| {
        let bearer = bearer.clone();
        async move { read_projection_value(endpoint.origin(), &bearer, &thread_id).await }
    };
    let mut sighted = None;
    loop {
        if let RawProjection::Present(parent) = read(task.parent_thread_id.clone()).await {
            match sight_task(task, &parent) {
                Err(contradiction) => return Verification::Contradicted(contradiction.0),
                Ok(TaskSighting::Absent) => {}
                Ok(TaskSighting::Pending) => sighted = Some(task.task_id()),
                Ok(TaskSighting::Child(child_id)) => {
                    sighted = Some(task.task_id());
                    if let RawProjection::Present(child) = read(child_id).await {
                        match verify_child(task, &parent, &child) {
                            Ok(Some(verified)) => return Verification::Verified(verified),
                            Ok(None) => {}
                            Err(contradiction) => {
                                return Verification::Contradicted(contradiction.0)
                            }
                        }
                    }
                }
            }
        }
        if Instant::now() + POLL > deadline {
            return Verification::Pending(sighted);
        }
        tokio::time::sleep(POLL).await;
    }
}
