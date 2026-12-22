use super::*;
use crate::test_delegation_fixture::{recorded, recorded_task};

#[test]
fn the_command_is_the_recorded_request() {
    let command = recorded_task().command();
    assert_eq!(command.tag, "orchestration.dispatchCommand");
    assert_eq!(command.payload, recorded()["request"]);
}

#[test]
fn the_derived_ids_are_the_ones_t3_made() {
    let task = recorded_task();
    let recorded = recorded();
    let row = &recorded["parent"]["projection"]["subagents"][0];
    assert_eq!(row["id"], task.task_id());
    assert_eq!(row["childThreadId"], task.child_thread_id());
    assert_eq!(
        recorded["child"]["projection"]["messages"][0]["id"],
        task.message_id()
    );
}

#[test]
fn the_task_text_names_the_parent_agent_and_the_subtask() {
    assert_eq!(
        delegation_task_text("CDN-1", "CDN-2", "Write the tests."),
        "[Delegated by the parent agent in Ticketry] The agent working on CDN-1 \
         delegated subtask CDN-2 to you.\n\nWrite the tests."
    );
}
