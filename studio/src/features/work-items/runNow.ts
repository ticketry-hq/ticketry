import { skipToken, useQuery } from "@apollo/client/react";
import { useSyncExternalStore } from "react";
import { launchFailureMessage, type ChosenRunHost } from "../agents/terminal";
import { toastRunNowLaunchRefusal } from "./runNowChatRefusal";
import { toast, useClientStore } from "../../state/clientStore";
import type {
  IssueType,
  ScopedWorkflowSettings,
  State,
  WorkItem,
} from "../../shared/api/types";
import { compactWorktrackerId, publicWorktrackerId } from "../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../shared/apollo/client";
import { getStatesSnapshot } from "../../features/projects";
import { getIssueTypesSnapshot } from "../settings";
import {
  RunNowRefusalError,
  runWorkItemNow,
} from "./internal/runNowTransport";
import {
  activateAcknowledgedTaskRunTab,
  watchNewTaskRunTab,
} from "./taskRunTabActivation";
import { WorkTrackerProjectOpenDocument } from "../projects";
import { WorkTrackerModuleOpenDocument } from "./generated/workItems.documents";
import { workItemFromIssue } from "./issueAdapter";
import { getWorkItemSnapshot } from "./queries";

type WorkflowTransitions = ScopedWorkflowSettings["transitions"];

const pendingIds = new Set<string>();
const pendingListeners = new Set<() => void>();

function publishPending(): void {
  pendingListeners.forEach((listener) => listener());
}

function setPending(issueId: string, pending: boolean): void {
  if (pending) pendingIds.add(issueId);
  else pendingIds.delete(issueId);
  publishPending();
}

function subscribePending(listener: () => void): () => void {
  pendingListeners.add(listener);
  return () => pendingListeners.delete(listener);
}

export function useRunNowPending(issueId: string): boolean {
  return useSyncExternalStore(
    subscribePending,
    () => pendingIds.has(issueId),
    () => false,
  );
}

export function useRunNowTransitions(
  projectId: string,
  issueTypeId: string | null,
  enabled: boolean,
): WorkflowTransitions | undefined {
  const query = useQuery(
    WorkTrackerProjectOpenDocument,
    enabled && issueTypeId
      ? {
          variables: { projectId: compactWorktrackerId(projectId) },
          client: studioApolloClient(),
          fetchPolicy: "cache-first",
        }
      : skipToken,
  );
  const type = query.data?.issue_types.nodes.find(
    (candidate) => publicWorktrackerId(candidate.id) === issueTypeId,
  );
  return type?.transitions.nodes.map((transition) => ({
    from_state_id: publicWorktrackerId(transition.from_state),
    to_state_id: publicWorktrackerId(transition.to_state),
    agent_allowed: transition.agent_allowed,
    handoff: transition.handoff,
  }));
}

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

export function isRunNowEligible(
  item: WorkItem,
  states: readonly State[],
  issueTypes: readonly IssueType[],
  transitions: WorkflowTransitions | undefined,
): boolean {
  const issueType = issueTypes.find((candidate) => candidate.id === item.issue_type);
  const ideas = namedState(states, "Ideas");
  const implement = namedState(states, "Implement");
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

interface CommittedConversion {
  readonly committed_state: { id: string; name: string } | null;
  readonly committed_issue_type: { id: string; name: string } | null;
}

/** Adopt the server-committed type and state on the item's one normalized row. */
function reconcileCommittedConversion(
  item: WorkItem,
  { committed_state: state, committed_issue_type: issueType }: CommittedConversion,
): void {
  if (!state) return;
  const client = studioApolloClient();
  const cacheId = client.cache.identify({
    __typename: "WorktrackerIssue",
    id: compactWorktrackerId(item.id),
  });
  if (!cacheId) return;
  client.cache.modify({
    id: cacheId,
    fields: {
      stateId: () => compactWorktrackerId(state.id),
      state: (_current, { toReference }) => toReference({
        __typename: "WorktrackerState",
        id: compactWorktrackerId(state.id),
      }),
      ...(issueType && {
        issueTypeId: () => compactWorktrackerId(issueType.id),
        issueType: (_current, { toReference }) => toReference({
          __typename: "WorktrackerIssuetype",
          id: compactWorktrackerId(issueType.id),
        }),
      }),
    },
  });
}

function committedConversionFromError(error: unknown): CommittedConversion {
  return error instanceof RunNowRefusalError
    ? error.body
    : { committed_state: null, committed_issue_type: null };
}

function conversionSummary({
  committed_state: state,
  committed_issue_type: issueType,
}: CommittedConversion): string {
  return state && issueType ? `${issueType.name} in ${state.name}` : "";
}

function refusalMessage(error: unknown): string {
  if (error instanceof RunNowRefusalError) {
    const { code, detail, remedy } = error.body;
    if (code === "binding_not_configured") {
      return "Configure the Implementation launch binding for Implement before trying again.";
    }
    if (code === "implementation_not_configured") {
      return "Add an Implementation issue type whose workflow includes Implement before trying again.";
    }
    if (code === "module_id_required") {
      return "Place this Story in a module before trying again.";
    }
    if (code === "run_now_not_eligible") {
      return "This Story is no longer eligible to Run now. Refresh its workflow and try again.";
    }
    if (code === "story_has_subtasks") {
      return "This Story has subtasks, so it cannot Run now.";
    }
    if (code === "no_activated_providers") return launchFailureMessage(error);
    if (remedy) return `${detail} Next action: ${remedy}`;
  }
  return launchFailureMessage(error);
}

/**
 * `host` is a person's choice ("Run in terminal" after a refusal, or the host
 * menu); absent, Rust resolves the stored default (D-9).
 */
export function startRunNow(
  item: WorkItem,
  moduleId: string | null,
  host?: ChosenRunHost,
): boolean {
  if (pendingIds.has(item.id)) return false;
  const projectOpen = studioApolloClient().readQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: compactWorktrackerId(item.project_id) },
    optimistic: true,
    returnPartialData: true,
  });
  const type = projectOpen?.issue_types?.nodes.find(
    (candidate) => publicWorktrackerId(candidate.id) === item.issue_type,
  );
  const transitions = type?.transitions.nodes.map((transition) => ({
    from_state_id: publicWorktrackerId(transition.from_state),
    to_state_id: publicWorktrackerId(transition.to_state),
    agent_allowed: transition.agent_allowed,
    handoff: transition.handoff,
  }));
  if (
    !isRunNowEligible(
      item,
      getStatesSnapshot(item.project_id),
      getIssueTypesSnapshot(item.project_id),
      transitions,
    )
  ) {
    return false;
  }

  setPending(item.id, true);
  const tabTarget = {
    taskId: item.id,
    projectId: item.project_id,
    moduleId,
  };
  const runTabWatch = watchNewTaskRunTab(tabTarget);
  void runWorkItemNow(item.id, host).then((response) => {
    runTabWatch.acknowledge();
    runTabWatch.cancel();
    reconcileCommittedConversion(item, response);
    activateAcknowledgedTaskRunTab(tabTarget, response.run);
    toast.success(`Converted to ${conversionSummary(response)}. Run now started.`);
  }).catch((error: unknown) => {
    runTabWatch.cancel();
    const committed = committedConversionFromError(error);
    reconcileCommittedConversion(item, committed);
    const converted = conversionSummary(committed);
    if (toastRunNowLaunchRefusal(error, item, moduleId, {
      host,
      retry: () => startRunNow(item, moduleId, host),
      runAgainInTerminal: () => startRunNow(item, moduleId, "terminal"),
    })) return;
    toast.error(
      `Run now could not be started: ${refusalMessage(error)}`
        + (converted ? ` It is now ${converted}.` : ""),
    );
  }).finally(() => setPending(item.id, false));
  return true;
}

export function startRunNowForSelectedItem(): boolean {
  const ui = useClientStore.getState();
  const opened = ui.selectedModuleId
    ? studioApolloClient().readQuery({
        query: WorkTrackerModuleOpenDocument,
        variables: { moduleId: compactWorktrackerId(ui.selectedModuleId) },
        optimistic: true,
        returnPartialData: true,
      })
    : undefined;
  const row = opened?.work_items?.nodes.find(
    (candidate) => publicWorktrackerId(candidate.id) === ui.selectedTaskId,
  );
  const item = row
    ? workItemFromIssue(row)
    : getWorkItemSnapshot(ui.selectedTaskId);
  return item ? startRunNow(item, ui.selectedModuleId) : false;
}
