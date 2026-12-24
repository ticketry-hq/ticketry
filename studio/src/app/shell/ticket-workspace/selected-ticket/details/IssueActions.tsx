import type { IssueType, State, WorkItem } from "../../../../../shared/api/types";
import IssueActionsMenu from "./IssueActionsMenu";
import { useRunNowItem } from "./useRunNowItem";

/** The ticket's ⋯ menu with the actions this ticket allows. */
export function IssueActions({ task, epicId, moduleId, states, issueTypes, onDelete }: {
  readonly task: WorkItem;
  /** Run now needs the ticket's own Module, not the selected one. */
  readonly epicId: string | null;
  readonly moduleId: string | null;
  readonly states: readonly State[];
  readonly issueTypes: readonly IssueType[];
  readonly onDelete: () => Promise<void>;
}) {
  const runNow = useRunNowItem(task, epicId, states, issueTypes);
  return (
    <>
      {/* The menu closes on the press, so the wait shows beside it. */}
      <span aria-live="polite" className="text-xs text-text-muted">{runNow.item?.pending ? "Running now…" : ""}</span>
      <IssueActionsMenu
        taskId={task.id}
        moduleId={moduleId}
        hasSubtasks={task.sub_issues_count > 0}
        runNow={runNow.item}
        onDelete={onDelete}
      />
      {runNow.prompt}
    </>
  );
}
