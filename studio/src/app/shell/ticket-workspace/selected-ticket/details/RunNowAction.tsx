import type { IssueType, State, WorkItem } from "../../../../../shared/api/types";
import {
  isRunNowEligible,
  startRunNow,
  useRunNowPending,
  useRunNowTransitions,
} from "../../../../../features/work-items";
import {
  RunSplitButton,
  useRunHostOverride,
} from "../../../../../features/agents/run-host";
import { KeyBadge } from "../../../../../shared/ui/KeyChordHint";
import { useGlobalShortcutLabel } from "../../../../navigation/useGlobalShortcutLabel";

export function RunNowAction({
  item,
  moduleId,
  states,
  issueTypes,
}: {
  item: WorkItem;
  moduleId: string | null;
  states: readonly State[];
  issueTypes: readonly IssueType[];
}) {
  const issueType = issueTypes.find((candidate) => candidate.id === item.issue_type);
  const currentState = states.find((candidate) => candidate.id === item.state);
  const transitions = useRunNowTransitions(
    item.project_id,
    item.issue_type,
    issueType?.name === "Story" && currentState?.name === "Ideas",
  );
  const pending = useRunNowPending(item.id);
  const shortcut = useGlobalShortcutLabel("run-now");
  const override = useRunHostOverride();
  if (!isRunNowEligible(item, states, issueTypes, transitions)) return null;

  return (
    <RunSplitButton
      name="Run now"
      pendingLabel="Running now…"
      pending={pending}
      onRun={() => startRunNow(item, moduleId)}
      onChoose={(host) => startRunNow(item, moduleId, host)}
      override={override}
    >
      {pending ? "Running now…" : "Run now"}
      {shortcut && !pending ? <KeyBadge>{shortcut}</KeyBadge> : null}
    </RunSplitButton>
  );
}
