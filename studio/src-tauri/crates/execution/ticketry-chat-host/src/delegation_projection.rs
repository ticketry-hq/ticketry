//! Reads a delegation out of T3's thread projections (CDN-4086
//! `evidence.mjs`, recorded in `snapshots/delegation-0.1.14.json`).
//!
//! The parent must have exactly one running run with a root node; the child
//! inherits the parent thread's model selection and modes. A child thread is
//! believed only when the parent's delegated-task row names it and the
//! child's own lineage, fork point, spawn transfer and single prompt all
//! point back at that row. Anything missing is still pending; anything that
//! disagrees is a contradiction and nothing is opened.

use serde_json::Value;

use crate::delegation_commands::DelegatedTask;

/// The providers a delegated child may run on.
const PROVIDERS: [&str; 2] = ["codex", "claudeAgent"];

/// A parent thread that may delegate right now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ParentStanding {
    pub(crate) project_id: String,
    pub(crate) run_id: String,
    pub(crate) root_node_id: String,
    pub(crate) model_selection: Value,
    pub(crate) runtime_mode: String,
    pub(crate) interaction_mode: String,
}

/// Why a parent thread may not delegate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParentRefusal {
    /// No run of the parent thread is running now.
    NotRunning,
    /// More than one run is running; the delegating turn is not known.
    Ambiguous,
    /// The parent runs on a provider a child cannot use.
    ProviderUnsupported(String),
    /// The projection is not the parent thread or lacks a field it needs.
    Unreadable(String),
}

/// The parent's running turn and the selection a child inherits.
pub(crate) fn parent_standing(
    projection: &Value,
    thread_id: &str,
) -> Result<ParentStanding, ParentRefusal> {
    let thread = &projection["thread"];
    if thread["id"].as_str() != Some(thread_id) {
        return Err(ParentRefusal::Unreadable("another thread".into()));
    }
    let running: Vec<&Value> = list(projection, "runs")
        .iter()
        .filter(|run| run["status"] == "running")
        .collect();
    let run = match running.as_slice() {
        [] => return Err(ParentRefusal::NotRunning),
        [run] => *run,
        _ => return Err(ParentRefusal::Ambiguous),
    };
    let field = |value: &Value, name: &str| {
        value[name]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| ParentRefusal::Unreadable(name.to_owned()))
    };
    let instance = field(&thread["modelSelection"], "instanceId")?;
    if !PROVIDERS.contains(&instance.as_str()) {
        return Err(ParentRefusal::ProviderUnsupported(instance));
    }
    Ok(ParentStanding {
        project_id: field(thread, "projectId")?,
        run_id: field(run, "id")?,
        root_node_id: field(run, "rootNodeId")?,
        model_selection: thread["modelSelection"].clone(),
        runtime_mode: field(thread, "runtimeMode")?,
        interaction_mode: field(thread, "interactionMode")?,
    })
}

/// What the parent's projection says about one delegation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TaskSighting {
    /// No delegated-task row for the command yet.
    Absent,
    /// The row exists; its child thread is not named yet.
    Pending,
    /// The row names its child thread.
    Child(String),
}

/// A projection that disagrees with the command; nothing may be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Contradiction(pub(crate) String);

fn contradiction(what: &str) -> Contradiction {
    Contradiction(what.to_owned())
}

fn list<'a>(projection: &'a Value, key: &str) -> &'a [Value] {
    projection[key].as_array().map_or(&[], Vec::as_slice)
}

fn require(holds: bool, what: &str) -> Result<(), Contradiction> {
    holds.then_some(()).ok_or_else(|| contradiction(what))
}

/// Finds the command's delegated-task row in the parent projection.
pub(crate) fn sight_task(
    task: &DelegatedTask,
    parent: &Value,
) -> Result<TaskSighting, Contradiction> {
    require(
        parent["thread"]["id"] == task.parent_thread_id.as_str(),
        "the parent projection is another thread",
    )?;
    let task_id = task.task_id();
    let rows: Vec<&Value> = list(parent, "subagents")
        .iter()
        .filter(|row| row["id"] == task_id.as_str())
        .collect();
    let row = match rows.as_slice() {
        [] => return Ok(TaskSighting::Absent),
        [row] => *row,
        _ => return Err(contradiction("the parent holds the task twice")),
    };
    require(row["origin"] == "app_owned", "the task is not app owned")?;
    require(
        row["providerInstanceId"] == task.model_selection["instanceId"]
            && row["modelSelection"] == task.model_selection,
        "the task runs on another model",
    )?;
    require(
        row["threadId"] == task.parent_thread_id.as_str()
            && row["runId"] == task.parent_run_id.as_str()
            && row["parentNodeId"] == task.parent_node_id.as_str(),
        "the task hangs off another turn",
    )?;
    match &row["childThreadId"] {
        Value::Null => Ok(TaskSighting::Pending),
        Value::String(child) if *child == task.child_thread_id() => {
            Ok(TaskSighting::Child(child.clone()))
        }
        _ => Err(contradiction("the task names another child thread")),
    }
}

/// A child thread proven to be the command's delegated child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VerifiedChild {
    pub(crate) task_id: String,
    pub(crate) child_thread_id: String,
    pub(crate) child_run_id: String,
}

/// Checks the child projection against the parent's row. `Ok(None)` is
/// still pending: the spawn, its run or its prompt has not landed yet.
pub(crate) fn verify_child(
    task: &DelegatedTask,
    parent: &Value,
    child: &Value,
) -> Result<Option<VerifiedChild>, Contradiction> {
    let thread = &child["thread"];
    let child_id = task.child_thread_id();
    require(thread["id"] == child_id.as_str(), "the child is another thread")?;
    require(
        thread["projectId"] == parent["thread"]["projectId"],
        "the child is in another project",
    )?;
    require(
        thread["lineage"]["parentThreadId"] == task.parent_thread_id.as_str()
            && thread["lineage"]["relationshipToParent"] == "subagent",
        "the child names another parent",
    )?;
    require(
        thread["forkedFrom"]["type"] == "node"
            && thread["forkedFrom"]["nodeId"] == task.task_id().as_str(),
        "the child forked from another node",
    )?;
    let spawn = list(child, "contextTransfers").iter().find(|row| {
        row["type"] == "subagent_spawn"
            && row["sourceThreadId"] == task.parent_thread_id.as_str()
            && row["targetThreadId"] == child_id.as_str()
    });
    let runs = list(child, "runs");
    let messages = list(child, "messages");
    let Some(run_id) = spawn.and_then(|row| row["targetRunId"].as_str()) else {
        return Ok(None);
    };
    if runs.is_empty() || messages.is_empty() {
        return Ok(None);
    }
    let run = runs
        .iter()
        .find(|run| run["id"] == run_id)
        .ok_or_else(|| contradiction("the spawn names a run the child lacks"))?;
    let message_id = task.message_id();
    require(
        run["userMessageId"] == message_id.as_str(),
        "the child run answers another message",
    )?;
    let prompts: Vec<&Value> = messages
        .iter()
        .filter(|message| message["role"] == "user")
        .collect();
    require(prompts.len() == 1, "the child holds more than one prompt")?;
    let prompt = prompts[0];
    require(
        prompt["id"] == message_id.as_str()
            && prompt["senderThreadId"] == task.parent_thread_id.as_str()
            && prompt["runId"] == run_id
            && prompt["text"] == task.task.as_str(),
        "the child prompt is not the delegated brief",
    )?;
    require(runs.len() == 1, "the child holds more than one run")?;
    Ok(Some(VerifiedChild {
        task_id: task.task_id(),
        child_thread_id: child_id,
        child_run_id: run_id.to_owned(),
    }))
}

#[cfg(test)]
#[path = "delegation_projection_tests.rs"]
mod tests;
