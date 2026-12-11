import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import type { ChatTab } from "../features/agent-chat";
import { writeMoveFeedback } from "../features/board-sharing/chatMoveFeedback";
import { useMovedChatTabs } from "../features/task-workspace/internal/useMovedChatTabs";
import { useClientStore } from "../state/clientStore";
import { readStudioWorkspaceTargets } from "../features/workspace-state/studioWorkspaceTarget";

const ticket = "move-ticket";
const source = "run-home";
const destination = "run-office";
const continuationId = `board:office:${destination}`;
const other = "run-other";

const tab = (runId: string, ticketChatName = runId): ChatTab => ({
  runId, hosted: true, terminalSessionId: null, label: "Verify layout", ticketChatName,
  ended: false, endKind: null, outsideActivityAt: null,
});
const original = tab(source, "Chat 123 · Workflow");
const continued: ChatTab = {
  ...tab(continuationId),
  location: {
    mac_id: "office", mac_name: "Office", person_id: "owner", person_name: "Owner",
    source_run_id: destination, remote: true, last_known: false,
    t3_environment_id: "env-office", t3_thread_id: "fresh-thread",
  },
};
const unrelated = tab(other);
const received = new Map([[source, original], [other, unrelated], [continuationId, continued]]);

function commitMove(sourceRetired: boolean) {
  writeMoveFeedback(source, {
    kind: "moved",
    attempt: {
      request: { operationId: "move", runId: source, destinationMacId: "office" },
      destinationName: "Office",
      destinationHere: false,
    },
    outcome: { kind: "moved", destinationRunId: destination, destinationMacId: "office", sourceRetired },
  });
}

afterEach(() => {
  writeMoveFeedback(source, null);
  useClientStore.getState().resetWorkspaces();
  localStorage.clear();
});

it.each([source, other])("[overhaul-970] keeps the original and opens the verified fresh tab while respecting the selected chat (%s)", (selected) => {
  useClientStore.getState().selectChatRun(ticket, source);
  const initial = new Map([
    [source, original], [other, unrelated],
    [continuationId, { ...continued, location: { ...continued.location!, mac_id: "another-mac" } }],
  ]);
  const { result, rerender } = renderHook(
    ({ tabs }) => useMovedChatTabs(tabs, ticket, "studio"),
    { initialProps: { tabs: initial } },
  );
  act(() => commitMove(selected !== source));
  expect(result.current.has(source)).toBe(true);
  if (selected !== source) {
    act(() => useClientStore.getState().selectChatRun(ticket, selected));
  }
  expect(useClientStore.getState().workspaces[ticket]?.activeChatRunId).toBe(selected);

  rerender({ tabs: received });
  expect([...result.current.keys()]).toEqual([source, other, continuationId]);
  expect(result.current.get(continuationId)).toBe(continued);
  expect(result.current.get(source)).toBe(original);
  expect(useClientStore.getState().workspaces[ticket]?.activeChatRunId)
    .toBe(selected === source ? continuationId : other);
  if (selected === source) {
    expect(readStudioWorkspaceTargets()[ticket]).toEqual({ kind: "chat", agentRunId: continuationId });
  }
  act(() => useClientStore.getState().selectChatRun(ticket, source));
  rerender({ tabs: new Map(received) });
  expect(useClientStore.getState().workspaces[ticket]?.activeChatRunId).toBe(source);
});
