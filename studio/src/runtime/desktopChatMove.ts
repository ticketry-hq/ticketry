import { readAgentRun, readAgentStatusHolding, subscribeAgentStatusHolding } from "../features/agents/status/apolloHolding";
import { compactWorktrackerId } from "../shared/api/generatedWorktracker";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";
import type { ChatMoveOutcome, ChatMoveRuntime, ChatMoveTarget } from "./moveChat";

function record(value: unknown): Record<string, unknown> {
  if (value && typeof value === "object" && !Array.isArray(value)) return value as Record<string, unknown>;
  throw new Error("Ticketry returned unreadable chat Move information.");
}

function text(value: unknown): string {
  if (typeof value === "string" && value.trim()) return value;
  throw new Error("Ticketry returned unreadable chat Move information.");
}

function parseTarget(value: unknown): ChatMoveTarget {
  const { macId, name, here, availability } = record(value);
  if (typeof here !== "boolean") throw new Error("Ticketry returned an unreadable chat Move target.");
  const identity = { macId: text(macId), name: text(name), here };
  const detail = record(availability);
  switch (detail.kind) {
    case "ready":
      return { ...identity, availability: { kind: "ready" } };
    case "unavailable":
      return { ...identity, availability: { kind: "unavailable", reason: text(detail.reason) } };
    case "needs-folder": {
      const { sourceMacId, repositoryAddress } = record(detail.repository);
      return { ...identity, availability: {
        kind: "needs-folder", repository: { sourceMacId: text(sourceMacId), repositoryAddress: text(repositoryAddress) },
      } };
    }
    default:
      throw new Error("Ticketry returned an unreadable chat Move target.");
  }
}

function parseOutcome(value: unknown, sourceRunId: string, expectedMacId: string): ChatMoveOutcome {
  const answer = record(value);
  switch (answer.kind) {
    case "moved": {
      const destinationRunId = text(answer.destinationRunId);
      const destinationMacId = text(answer.destinationMacId);
      if (destinationMacId !== expectedMacId ||
          compactWorktrackerId(destinationRunId) === compactWorktrackerId(sourceRunId)) break;
      if (answer.sourceRetired !== undefined && typeof answer.sourceRetired !== "boolean") break;
      return {
        kind: "moved", destinationRunId, destinationMacId,
        ...(answer.sourceRetired === undefined ? {} : { sourceRetired: answer.sourceRetired }),
      };
    }
    case "pending":
      return { kind: "pending" };
    case "checkout_blocked":
      return { kind: "checkout_blocked", reason: text(answer.reason) };
    case "conflict":
      return { kind: "conflict", sourceMacName: text(answer.sourceMacName), destinationMacName: text(answer.destinationMacName) };
    case "refused":
      if (answer.codeCopied !== undefined && typeof answer.codeCopied !== "boolean") break;
      if (answer.retrySameOperation !== undefined && typeof answer.retrySameOperation !== "boolean") break;
      return {
        kind: "refused", reason: text(answer.reason),
        ...(answer.codeCopied === undefined ? {} : { codeCopied: answer.codeCopied }),
        ...(answer.retrySameOperation === undefined ? {} : { retrySameOperation: answer.retrySameOperation }),
      };
  }
  throw new Error("Ticketry returned an unreadable chat Move outcome.");
}

function ticketRunStatus(sourceRunId: string): string {
  const run = readAgentRun(sourceRunId);
  if (!run?.task_id) return "";
  const taskId = compactWorktrackerId(run.task_id);
  const siblings = Object.values(readAgentStatusHolding().runs)
    .filter((candidate) => candidate.scope === "task" && candidate.task_id !== null &&
      compactWorktrackerId(candidate.task_id) === taskId)
    .sort((a, b) => a.agent_run_id.localeCompare(b.agent_run_id));
  return JSON.stringify(siblings.map((candidate) => [
    candidate.agent_run_id, candidate.host, candidate.state, candidate.effective_state, candidate.closed_at,
    candidate.board_location?.mac_id, candidate.board_location?.last_known,
    candidate.board_location?.t3_environment_id, candidate.board_location?.t3_thread_id,
  ]));
}

export function desktopChatMove(
  invoke: DesktopInvoke,
  listen?: DesktopRuntimeListen,
  subscribeToMembershipRefresh?: (refresh: () => void) => () => void,
): ChatMoveRuntime {
  return {
    subscribe(runId, listener) {
      let active = true;
      let request = 0;
      const refresh = () => {
        const revision = ++request;
        void invoke<unknown>("desktop_board_chat_move_targets", { runId }).then((value) => {
          if (!Array.isArray(value)) throw new Error("Ticketry returned unreadable chat Move targets.");
          return value.map(parseTarget);
        }).then(
          (targets) => { if (active && request === revision) listener(targets); },
          () => { if (active && request === revision) listener([]); },
        );
      };
      let status = ticketRunStatus(runId);
      const stopStatus = subscribeAgentStatusHolding(() => {
        const next = ticketRunStatus(runId);
        if (status === next) return;
        status = next;
        refresh();
      });
      const stopMembershipRefresh = subscribeToMembershipRefresh?.(refresh);
      const board = listen?.("desktop-board-membership-changed", refresh);
      if (board) void board.then(() => { if (active) refresh(); }, () => { if (active) refresh(); });
      else refresh();
      return () => {
        active = false;
        stopStatus();
        stopMembershipRefresh?.();
        void board?.then((stop) => stop(), () => {});
      };
    },
    async move(request) {
      const result = await invoke<unknown>("desktop_move_board_chat", { ...request });
      return parseOutcome(result, request.runId, request.destinationMacId);
    },
  };
}
