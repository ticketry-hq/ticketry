import { EndChatControl } from "../../agent-chat";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { IconAlertTriangle } from "../../../shared/ui/icons";
import { CHAT_RUN_HOST, isLiveAgentRunState, selectRunState } from "../status";
import { useAgentStatusSelection } from "../status/hooks";

/** The attention reason a chat run's first turn sets with no handshake (D-6). */
export const CHAT_MCP_UNREACHED = "ticketry_mcp_unreached";
export const CHAT_MCP_UNREACHED_MESSAGE =
  "Agent has not reached Ticketry. It cannot move this ticket.";

/**
 * The ticket's warning when its chat agent finished a turn without reaching
 * Ticketry: the chat stays live, but its agent cannot move the ticket.
 * Nothing ends the run by itself; End run (asks first) is the way out, and a
 * later handshake clears the warning.
 */
export function ChatMcpAttentionAction({ issueId }: { issueId: string }) {
  const runId = useAgentStatusSelection((holding) => {
    const task = compactWorktrackerId(issueId);
    const run = Object.values(holding.runs).find((candidate) =>
      candidate.host === CHAT_RUN_HOST &&
      !candidate.board_location?.remote &&
      candidate.task_id !== null &&
      compactWorktrackerId(candidate.task_id) === task &&
      candidate.attention_reason === CHAT_MCP_UNREACHED &&
      isLiveAgentRunState(selectRunState(holding, candidate.agent_run_id)));
    return run?.agent_run_id ?? null;
  });
  if (!runId) return null;

  return (
    <div
      role="status"
      data-testid="chat-mcp-attention"
      className="flex items-center gap-2 border-b border-lifecycle-attention/40 bg-lifecycle-attention/10 px-4 py-1.5 text-sm text-text-primary"
    >
      <span aria-hidden="true" className="flex-none text-lifecycle-attention">
        <IconAlertTriangle size={14} />
      </span>
      <span className="flex-1">{CHAT_MCP_UNREACHED_MESSAGE}</span>
      <EndChatControl runId={runId} title="this ticket's chat run" />
    </div>
  );
}
