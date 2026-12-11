import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ChatWorkspaceTab } from "../features/agent-chat/ChatWorkspaceTab";
import { TaskChatSummary, useHasLiveTaskChat } from "../features/agent-chat/TaskChatSummary";
import { useChatTabs } from "../features/agent-chat/useChatTabs";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import type { RunRecord } from "../features/agents/status";
import { applyRunStatusFrame } from "../features/agents/status/stream/runStatusHolding";
import { lifecycleStatusFrame, statusRunHolding } from "../features/agents/status/testing/durableStatusFrames";
import { RunSplitButton } from "../features/agents/run-host/RunSplitButton";

vi.mock("../features/agent-chat/chatEndpoint", () => ({
  useChatEndpoint: () => null,
  threadForRun: () => null,
}));

const begun = "2026-12-10T10:00:00Z";
const finished = "2026-12-10T10:01:00Z";
const issue = "story-1";
const first = {
  agent_run_id: "workflow-00000001", scope: "task", task_id: issue,
  module_id: "module-1", agent: "codex", host: "t3_thread", workflow_chat: true,
  state: "working", started_at: begun, updated_at: begun,
} satisfies RunRecord;
const second = {
  ...first, agent_run_id: "added-00000002", workflow_chat: false, state: "needs_input",
} satisfies RunRecord;

function Workspace({ onAdd }: { onAdd: () => void }) {
  const tabs = useChatTabs({
    terminalTabs: [], projectId: null, moduleId: null, conversationRunId: null,
    taskId: issue, ticketTitle: "Sketch road",
  });
  const adding = useHasLiveTaskChat(issue);
  return (
    <>
      <TaskChatSummary taskId={issue} />
      <div role="tablist">
        {Array.from(tabs.values(), (chat) => (
          <ChatWorkspaceTab
            key={chat.runId}
            chat={chat}
            terminalLabel={null}
            renderTab={(tab) => (
              <button type="button" role="tab" aria-label={tab.accessibleName} title={tab.title}>
                {tab.label} {tab.badge}
              </button>
            )}
          />
        ))}
      </div>
      <RunSplitButton
        name={adding ? "Add chat" : "Run item"}
        addingChat={adding}
        pending={false}
        pendingLabel="Starting…"
        onRun={onAdd}
        onChoose={onAdd}
        override={{ offered: true, defaultHost: "t3_thread", chatNote: null }}
      >
        {adding ? "Add chat" : "Run"}
      </RunSplitButton>
    </>
  );
}

afterEach(() => {
  cleanup();
  useAgentStatusStore.setState({ runs: {} });
  window.history.replaceState({}, "", "/");
});

it("[overhaul-947] adds separately named task chats, identifies attention, and keeps ended tabs beside live ones", () => {
  window.history.replaceState({}, "", "/?agent-chat=1");
  useAgentStatusStore.setState({ projectId: "project-1", runs: { [first.agent_run_id]: first } });
  render(<Workspace onAdd={vi.fn(() => useAgentStatusStore.getState().upsertRun(second))} />);
  const workflow = screen.getByRole("tab", { name: "Chat 00000001 · Workflow for Sketch road" });
  expect(workflow).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
  fireEvent.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Add chat (default)" }));
  const added = screen.getByRole("tab", { name: "Chat 00000002 for Sketch road" });
  expect(screen.getByTestId("task-chat-summary")).toHaveTextContent("2 chats · Chat 00000002 needs attention");

  act(() => useAgentStatusStore.getState().applyState(first.agent_run_id, "exited", finished));
  expect(workflow).toHaveAttribute("title", expect.stringContaining("(ended)"));
  expect(added).not.toHaveAttribute("title", expect.stringContaining("(ended)"));

  act(() => useAgentStatusStore.getState().applyState(second.agent_run_id, "exited", finished));
  expect(screen.getAllByRole("tab")).toHaveLength(2);
  expect(added).toHaveAttribute("title", expect.stringContaining("(ended)"));
  expect(screen.queryByTestId("task-chat-summary")).not.toBeInTheDocument();
});

it("[overhaul-953] shows each chat's board owner and marks an offline run's latest status", () => {
  window.history.replaceState({}, "", "/?agent-chat=1");
  const remote: RunRecord = {
    ...first,
    agent_run_id: "board:mini:workflow-00000001",
    board_location: {
      mac_id: "mini",
      mac_name: "Mini",
      person_id: "person-1",
      person_name: "Mina",
      source_run_id: first.agent_run_id,
      remote: true,
      last_known: false,
      t3_environment_id: "mini-environment",
      t3_thread_id: "thread-1",
    },
  };
  useAgentStatusStore.setState({ projectId: "project-1", runs: {
    [remote.agent_run_id]: remote, [second.agent_run_id]: second,
  } });
  render(<Workspace onAdd={vi.fn()} />);
  const name = "Chat 00000001 · Workflow for Sketch road · Mina on Mini";
  expect(screen.getByRole("tab", { name })).toHaveTextContent("Mina on Mini");
  expect(screen.getByRole("tab", { name: "Chat 00000002 for Sketch road" })).toBeVisible();
  expect(screen.getByTestId("task-chat-summary")).toHaveTextContent("Mina on Mini");

  const location = { ...remote.board_location!, last_known: true };
  const frame = lifecycleStatusFrame({
    projectId: "project-1", agentRunId: remote.agent_run_id, at: begun, state: "working",
  });
  act(() => {
    const result = applyRunStatusFrame({
      ...frame,
      payload: {
        ...(frame.payload as Record<string, unknown>),
        run: statusRunHolding({ ...remote, project_id: "project-1", board_location: location }),
      },
    });
    expect(result).toBe("applied");
  });
  expect(screen.getByRole("tab", { name: `${name} · Last known` })).toBeVisible();
  expect(screen.getByTestId("task-chat-summary")).toHaveTextContent("Mina on Mini · Last known");
});
