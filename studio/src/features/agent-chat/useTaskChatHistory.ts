import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { useQuery } from "@apollo/client/react";
import { studioApolloClient } from "../../shared/apollo/client";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { CHAT_RUN_HOST, retainRestoredAgentRun, type RunRecord } from "../agents/status";
import {
  TaskChatRunsDocument,
  type TaskChatHistoryFieldsFragment,
} from "../agents/terminal/generated/taskChatRuns.documents";
import { chatAvailable } from "./chatTabGate";

const EMPTY: readonly TaskChatHistoryFieldsFragment[] = [];

export function useTaskChatHistory(
  taskId: string | null,
  projectId: string | null,
  moduleId: string | null,
  title: string | null,
) {
  const issueId = taskId?.trim() ? compactWorktrackerId(taskId) : "";
  const enabled = chatAvailable() && Boolean(issueId && projectId);
  const client = studioApolloClient();
  const variables = useMemo(() => ({ issueId }), [issueId]);
  const query = useQuery(TaskChatRunsDocument, { client, variables, skip: !enabled });
  // During a refetch Apollo's observable can still return its previous
  // result. Read normalized fields from the cache so a committed reopen
  // takes effect even while that older network request is unresolved.
  const read = useCallback(() => enabled
    ? client.cache.readQuery({ query: TaskChatRunsDocument, variables }) : null,
  [client, enabled, variables]);
  const subscribe = useCallback((changed: () => void) => enabled
    ? client.cache.watch({ query: TaskChatRunsDocument, variables, optimistic: true, callback: changed })
    : () => {}, [client, enabled, variables]);
  const data = useSyncExternalStore(subscribe, read, read);
  const ended = data?.ended?.nodes ?? EMPTY;
  const reopened = data?.reopened?.nodes ?? EMPTY;
  const closed = data?.closed?.nodes ?? EMPTY;
  const latest = data?.latest?.nodes ?? EMPTY;
  const runs = useMemo(() => {
    if (!issueId || !projectId) return [];
    const open = [...reopened, ...ended].slice(0, 20);
    const rows = new Map([...open, ...closed, ...latest].map((row) => [row.id, row]));
    return [...rows.values()].map((row): RunRecord => {
      const state = row.status === "lost" ? "lost" : "exited";
      return {
        agent_run_id: compactWorktrackerId(row.id),
        project_id: projectId,
        task_id: issueId,
        module_id: moduleId ?? issueId,
        agent: row.agent,
        host: CHAT_RUN_HOST,
        scope: "task",
        state,
        effective_state: state,
        started_at: row.startedAt,
        updated_at: row.endedAt ?? row.startedAt,
        outside_activity_at: row.outsideActivityAt,
        closed_at: row.closedAt,
        reopened_at: row.reopenedAt,
      };
    });
  }, [closed, ended, issueId, latest, moduleId, projectId, reopened]);

  useEffect(() => {
    for (const run of runs) retainRestoredAgentRun(run);
  }, [runs]);

  const closedChats = useMemo(() => closed.flatMap((row) =>
    row.t3ThreadId && row.closedAt
      ? [{
        runId: compactWorktrackerId(row.id),
        title: row.conversationTitle?.trim() || title || "Chat",
        closedAt: row.closedAt,
        closedBy: row.closedBy,
      }]
      : []
  ), [closed, title]);
  return { runs, closedChats, resolved: !enabled || (!query.loading && data !== null) };
}
