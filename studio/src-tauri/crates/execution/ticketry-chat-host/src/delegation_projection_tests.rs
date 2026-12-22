use serde_json::{json, Value};

use super::*;
use crate::test_delegation_fixture::{
    recorded_before, recorded_child, recorded_parent, recorded_task,
};

#[test]
fn a_running_parent_gives_its_turn_and_selection() {
    let standing = parent_standing(&recorded_before(), "parent-4086").unwrap();
    let task = recorded_task();
    assert_eq!(standing.run_id, task.parent_run_id);
    assert_eq!(standing.root_node_id, task.parent_node_id);
    assert_eq!(standing.model_selection, task.model_selection);
    assert_eq!(standing.runtime_mode, "auto");
    assert_eq!(standing.interaction_mode, "default");
    assert_eq!(standing.project_id, "c4086000-0000-4000-8000-000000000002");
}

#[test]
fn a_parent_without_exactly_one_running_turn_may_not_delegate() {
    let mut idle = recorded_before();
    idle["runs"][0]["status"] = json!("completed");
    assert_eq!(
        parent_standing(&idle, "parent-4086"),
        Err(ParentRefusal::NotRunning)
    );
    let mut two = recorded_before();
    let run = two["runs"][0].clone();
    two["runs"].as_array_mut().unwrap().push(run);
    assert_eq!(
        parent_standing(&two, "parent-4086"),
        Err(ParentRefusal::Ambiguous)
    );
    let mut rootless = recorded_before();
    rootless["runs"][0]["rootNodeId"] = Value::Null;
    assert!(matches!(
        parent_standing(&rootless, "parent-4086"),
        Err(ParentRefusal::Unreadable(_))
    ));
    assert!(matches!(
        parent_standing(&recorded_before(), "another"),
        Err(ParentRefusal::Unreadable(_))
    ));
    let mut foreign = recorded_before();
    foreign["thread"]["modelSelection"]["instanceId"] = json!("cursor");
    assert_eq!(
        parent_standing(&foreign, "parent-4086"),
        Err(ParentRefusal::ProviderUnsupported("cursor".into()))
    );
}

#[test]
fn the_recorded_child_is_verified() {
    let task = recorded_task();
    let parent = recorded_parent();
    assert_eq!(
        sight_task(&task, &parent),
        Ok(TaskSighting::Child(task.child_thread_id()))
    );
    let verified = verify_child(&task, &parent, &recorded_child())
        .unwrap()
        .unwrap();
    assert_eq!(verified.task_id, task.task_id());
    assert_eq!(verified.child_thread_id, task.child_thread_id());
    assert_eq!(
        verified.child_run_id,
        recorded_child()["runs"][0]["id"].as_str().unwrap()
    );
}

#[test]
fn a_task_not_yet_seen_or_not_yet_spawned_is_pending() {
    let task = recorded_task();
    assert_eq!(
        sight_task(&task, &recorded_before()),
        Ok(TaskSighting::Absent)
    );
    let mut stale = recorded_parent();
    stale["subagents"][0]["childThreadId"] = Value::Null;
    assert_eq!(sight_task(&task, &stale), Ok(TaskSighting::Pending));
    for strip in ["contextTransfers", "runs", "messages"] {
        let mut early = recorded_child();
        early[strip] = json!([]);
        assert_eq!(
            verify_child(&task, &recorded_parent(), &early),
            Ok(None),
            "{strip}"
        );
    }
}

fn parent_with(edit: impl Fn(&mut Value)) -> Value {
    let mut parent = recorded_parent();
    edit(&mut parent["subagents"][0]);
    parent
}

#[test]
fn a_task_row_that_disagrees_is_a_contradiction() {
    let task = recorded_task();
    let edits: [(&str, Value); 6] = [
        ("origin", json!("native")),
        ("providerInstanceId", json!("claudeAgent")),
        ("runId", json!("run:other")),
        ("parentNodeId", json!("node:other")),
        ("threadId", json!("other")),
        ("childThreadId", json!("thread:other")),
    ];
    for (key, value) in edits {
        let parent = parent_with(|row| row[key] = value.clone());
        assert!(sight_task(&task, &parent).is_err(), "{key}");
    }
    let twice = {
        let mut parent = recorded_parent();
        let row = parent["subagents"][0].clone();
        parent["subagents"].as_array_mut().unwrap().push(row);
        parent
    };
    assert!(sight_task(&task, &twice).is_err());
}

#[test]
fn a_child_that_disagrees_is_a_contradiction() {
    let task = recorded_task();
    let parent = recorded_parent();
    let edits: [(&str, fn(&mut Value)); 8] = [
        ("project", |c| c["thread"]["projectId"] = json!("other")),
        ("lineage", |c| c["thread"]["lineage"]["parentThreadId"] = json!("other")),
        ("relationship", |c| {
            c["thread"]["lineage"]["relationshipToParent"] = json!("fork")
        }),
        ("fork", |c| c["thread"]["forkedFrom"]["nodeId"] = json!("other")),
        ("spawn run", |c| {
            c["contextTransfers"][0]["targetRunId"] = json!("run:missing")
        }),
        ("prompt", |c| c["messages"][0]["text"] = json!("another brief")),
        ("sender", |c| c["messages"][0]["senderThreadId"] = json!("other")),
        ("second run", |c| {
            let run = c["runs"][0].clone();
            let mut second = run.clone();
            second["id"] = json!("run:second");
            c["runs"] = json!([run, second]);
        }),
    ];
    for (name, edit) in edits {
        let mut child = recorded_child();
        edit(&mut child);
        assert!(verify_child(&task, &parent, &child).is_err(), "{name}");
    }
}
