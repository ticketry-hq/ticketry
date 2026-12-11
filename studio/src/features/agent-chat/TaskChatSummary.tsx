import { useAgentStatusSelection } from "../agents/status";
import { chatAvailable } from "./chatTabGate";
import { hasLiveTaskChat, sameTaskChatRuns, selectTaskChatRuns, taskChatName } from "./taskChatRuns";

export function useHasLiveTaskChat(taskId: string): boolean {
  const available = chatAvailable();
  return useAgentStatusSelection((holding) => available && hasLiveTaskChat(holding, taskId));
}

export function TaskChatSummary({ taskId }: { taskId: string }) {
  const available = chatAvailable();
  const runs = useAgentStatusSelection(
    (holding) => available ? selectTaskChatRuns(holding, taskId).filter((run) => !run.ended) : [],
    sameTaskChatRuns,
  );
  const withOwner = runs.filter((run) => run.location);
  if (runs.length < 2 && withOwner.length === 0) return null;
  const waiting = runs.filter((run) => run.needsAttention).map(taskChatName);
  const summary = `${runs.length} ${runs.length === 1 ? "chat" : "chats"}${waiting.length
    ? ` · ${waiting.join(", ")} ${waiting.length === 1 ? "needs" : "need"} attention`
    : ""}`;
  return (
    <span data-testid="task-chat-summary" title={summary} className="ml-2 min-w-0 truncate text-xs text-text-muted">
      {`${runs.length} ${runs.length === 1 ? "chat" : "chats"}`}
      {withOwner.map(({ runId, location }) => (
        <span key={runId}>
          {` · ${[location?.person_name, location?.mac_name].filter(Boolean).join(" on ")}`}
          {location?.last_known ? " · Last known" : null}
        </span>
      ))}
      {waiting.length ? (
        <span className="text-lifecycle-attention">
          {` · ${waiting.join(", ")} ${waiting.length === 1 ? "needs" : "need"} attention`}
        </span>
      ) : null}
    </span>
  );
}
