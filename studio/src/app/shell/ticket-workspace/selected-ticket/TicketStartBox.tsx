import { AgentStartBox } from "../../../../features/agent-start";
import { dispatchAgentRunAction } from "../../../../features/agents/actions/agentRunActions";
import { TEMP_TASK_ID } from "../../../../features/agents/types";
import { useCachedStates } from "../../../../features/projects";
import { useLaunchBindingStatesQuery } from "../../../../features/settings";
import { useWorkItem } from "../../../../features/work-items";
import { useProjectWorkflowSettings } from "../../../../features/workflows";
import { AGENT_RUN_ACTIONS } from "../../../navigation/actionIds";
import { useGlobalShortcutLabel } from "../../../navigation/useGlobalShortcutLabel";

const FINISHED = new Set(["completed", "cancelled"]);

/**
 * The start box over a ticket's details and documents. A finished ticket has
 * none; a stage with no launch configuration offers a plain chat.
 */
export function TicketStartBox({ issueId, moduleId, answersShortcut = false }: {
  readonly issueId: string;
  readonly moduleId: string | null;
  readonly answersShortcut?: boolean;
}) {
  const task = useWorkItem(issueId).data ?? null;
  const projectId = task?.project_id ?? null;
  const stage = useCachedStates(projectId).find((state) => state.id === task?.state);
  const workflow = useProjectWorkflowSettings(projectId)[task?.issue_type ?? ""];
  const { data: runnable } = useLaunchBindingStatesQuery(projectId);
  const shortcut = useGlobalShortcutLabel("normal-run-command");

  if (!task || !moduleId || task.id === TEMP_TASK_ID || !stage || FINISHED.has(stage.group)) return null;
  const runs = runnable?.[task.issue_type]?.includes(task.state!) === true;
  return (
    <AgentStartBox
      task={task}
      moduleId={moduleId}
      stageName={stage.name}
      binding={runs ? workflow?.launch_bindings.find((binding) => binding.state_id === task.state) ?? {} : null}
      shortcut={answersShortcut ? shortcut : null}
      answersShortcut={answersShortcut && runs}
      onOpenRun={(runId) => void dispatchAgentRunAction(AGENT_RUN_ACTIONS.focusAgentRun, { runId })}
    />
  );
}
