//! The threads a ticket run's agent started, so cleanup can stop them too.
//!
//! Primary: every thread in one shell snapshot (live and archived, any
//! project) whose `toolOverrides` switch the run's server on. T3's
//! `t3_thread_launch` copies the caller's overrides verbatim (handlers.ts:497),
//! so grandchildren match as well; G1's child probe confirmed it on a live
//! sidecar. Second: `orchestration.getThreadFamily` for forks and subagents
//! sharing the run thread's lineage. A `t3-code` child is its own lineage
//! root (`thread.create` carries no lineage), so the family alone misses it.
//! The read happens before the run thread's override is switched off.
//!
//! This is cleanup, not a boundary: an ended run's children are refused by
//! Ticketry anyway (D-16).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::rpc_connection::{RpcConnection, RpcError};
use crate::secret::BearerToken;
use crate::shell_snapshot::{fetch_shell, ShellThread};

pub(crate) const GET_THREAD_FAMILY: &str = "orchestration.getThreadFamily";

/// A ticket run's own thread and the server only it had switched on.
#[derive(Clone, Debug)]
pub(crate) struct RunServerThread {
    pub(crate) thread_id: String,
    pub(crate) server_name: String,
}

/// The children could not be read; nothing may be decided from them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChildThreadError;

/// Every child thread of `run`, its own thread left out, in id order.
pub(crate) async fn child_threads(
    origin: &str,
    bearer: &BearerToken,
    run: &RunServerThread,
) -> Result<Vec<String>, ChildThreadError> {
    let shell = fetch_shell(origin, bearer)
        .await
        .map_err(|_| ChildThreadError)?;
    let connection = RpcConnection::open(origin, bearer)
        .await
        .map_err(|_| ChildThreadError)?;
    let family = match connection
        .call(GET_THREAD_FAMILY, json!({"threadId": run.thread_id}))
        .await
    {
        Ok(answer) => family_ids(&answer),
        // T3 no longer knows the thread: it has no family to stop.
        Err(RpcError::Rejected { .. }) => Vec::new(),
        Err(_) => return Err(ChildThreadError),
    };
    Ok(children(run, &shell, family))
}

/// The union of the override criterion and the family, minus the run thread.
pub(crate) fn children(
    run: &RunServerThread,
    shell: &[ShellThread],
    family: Vec<String>,
) -> Vec<String> {
    let mut found: BTreeSet<String> = shell
        .iter()
        .filter(|thread| thread.enabled_servers.contains(&run.server_name))
        .map(|thread| thread.id.clone())
        .collect();
    found.extend(family);
    found.remove(&run.thread_id);
    found.into_iter().collect()
}

/// The thread ids in a `getThreadFamily` answer, wrapped or not.
fn family_ids(answer: &Value) -> Vec<String> {
    family_members(answer)
        .into_iter()
        .flatten()
        .filter_map(|thread| thread["id"].as_str().map(str::to_owned))
        .collect()
}

fn family_members(answer: &Value) -> Option<&[Value]> {
    answer
        .get("threads")
        .or_else(|| answer.pointer("/value/threads"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
}

/// Direct side chats of the parent. An unreadable family is different from
/// an empty one: the close cannot finish without knowing every target.
pub(crate) async fn side_chats(
    connection: &RpcConnection,
    parent: &str,
) -> Result<Vec<String>, ChildThreadError> {
    let answer = connection
        .call(GET_THREAD_FAMILY, json!({"threadId": parent}))
        .await
        .map_err(|_| ChildThreadError)?;
    let members = family_members(&answer).ok_or(ChildThreadError)?;
    let mut ids = BTreeSet::new();
    for thread in members {
        let lineage = &thread["lineage"];
        if lineage["sideChat"] == true && lineage["parentThreadId"] == parent {
            let id = thread["id"].as_str().ok_or(ChildThreadError)?;
            if id != parent {
                ids.insert(id.to_owned());
            }
        }
    }
    Ok(ids.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: &str, servers: &[&str]) -> ShellThread {
        ShellThread {
            id: id.into(),
            project_id: Some("p".into()),
            enabled_servers: servers.iter().map(|name| name.to_string()).collect(),
            named_servers: servers.iter().map(|name| name.to_string()).collect(),
            archived: false,
        }
    }

    fn run() -> RunServerThread {
        RunServerThread {
            thread_id: "thread-a".into(),
            server_name: "ticketry-r1".into(),
        }
    }

    #[test]
    fn a_tool_child_that_is_its_own_lineage_root_is_found_by_its_copied_override() {
        let shell = [
            thread("thread-a", &["ticketry-r1"]),
            thread("mcp:child", &["ticketry-r1"]),
            thread("mcp:grandchild", &["ticketry-r1"]),
        ];
        assert_eq!(
            children(&run(), &shell, vec!["thread-a".into()]),
            ["mcp:child", "mcp:grandchild"]
        );
    }

    #[test]
    fn forks_and_subagents_come_from_the_family() {
        let answer = json!({"threads": [{"id": "thread-a"}, {"id": "fork-1"}, {"id": "sub-1"}]});
        assert_eq!(
            children(
                &run(),
                &[thread("thread-a", &["ticketry-r1"])],
                family_ids(&answer)
            ),
            ["fork-1", "sub-1"]
        );
        let wrapped = json!({"value": {"threads": [{"id": "sub-2"}]}});
        assert_eq!(family_ids(&wrapped), ["sub-2"]);
    }

    #[test]
    fn a_thread_with_another_runs_server_is_not_a_child() {
        let shell = [
            thread("thread-a", &["ticketry-r1"]),
            thread("thread-b", &["ticketry-r2"]),
            thread("thread-c", &[]),
        ];
        assert!(children(&run(), &shell, Vec::new()).is_empty());
    }
}
