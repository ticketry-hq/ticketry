import type { IssueType, ScopedWorkflowSettings, State, WorkItem } from "../../shared/api/types";

/** The state Run now moves a Story to. */
export const RUN_NOW_TARGET_STATE = "Implement";

function namedState(
  states: readonly State[],
  name: string,
): (State & { id: string }) | null {
  const state = states.find(
    (candidate): candidate is State & { id: string } =>
      candidate.name === name && typeof candidate.id === "string",
  );
  return state ?? null;
}

/** Run now is for a Story in Ideas with no sub-tickets, whose workflow reaches Implement. */
export function isRunNowEligible(
  item: Pick<WorkItem, "issue_type" | "has_children" | "state">,
  states: readonly State[],
  issueTypes: readonly Pick<IssueType, "id" | "name">[],
  transitions: ScopedWorkflowSettings["transitions"] | undefined,
): boolean {
  const issueType = issueTypes.find((candidate) => candidate.id === item.issue_type);
  const ideas = namedState(states, "Ideas");
  const implement = namedState(states, RUN_NOW_TARGET_STATE);
  return (
    issueType?.name === "Story" &&
    !item.has_children &&
    item.state === ideas?.id &&
    transitions?.some(
      (transition) =>
        transition.from_state_id === ideas.id &&
        transition.to_state_id === implement?.id,
    ) === true
  );
}
