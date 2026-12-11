import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useModalStore } from "../app/modal";
import { SelectedTicketContent } from "../app/shell/ticket-workspace/selected-ticket/SelectedTicketContent";
import { TasksPane } from "../app/shell/ticket-workspace/tasks/TasksPane";
import { useSelectedInstantRunId } from "../app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation";
import { ChatTabBody } from "../features/agent-chat/ChatTabBody";
import { resetChatHostStatusForTests } from "../features/agent-chat/chatHostStatus";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import { scratchBucketId, useTerminalStore } from "../features/agents/terminal";
import type { RunRecord } from "../features/agents/status/types";
import { TEMP_TASK_ID } from "../features/agents/types";
import { seedModuleLinks } from "../features/module-links";
import { useStudioStore } from "../features/projects/store";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import {
  initializeStudioRuntime,
  studioRuntime,
  type AgentChatRuntime,
  type AgentChatStateEvent,
  type ChatHostStatus,
} from "../runtime";
import { resetStudioApolloClient } from "../shared/apollo/client";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../state/clientStore";
import {
  installDesktopGraphQlRuntime,
  terminalSessionReadExecutor,
  type RecordedGraphQlOperation,
} from "./desktopGraphQlRuntime";
import { seedModuleOpenFixture } from "./projectOpenFixture";

// Acceptance for the supervised chat host as the page sees it. The native
// chat view and the sidecar are faked at the runtime boundary; the
// Conversations list, the workspace and its chat tab are the real ones. A
// chat run never presents as Stalled (acceptance row 85) is covered with the
// other stall cases, not here.

vi.mock(
  "../features/task-workspace/terminals/selectedTicketTerminalLoader",
  () => ({
    loadSelectedTicketTerminal: async () => {},
    LazySelectedTicketTerminal: () => <div data-testid="selected-conversation-terminal" />,
  }),
);

vi.mock(
  "../app/shell/ticket-workspace/selected-ticket/details/SelectedTicketDetails",
  () => ({ SelectedTicketDetails: () => <div>Selected work item details</div> }),
);

const LIVE_CHAT = "chat-run-live";
const ENDED_CHAT = "chat-run-ended";
const TERMINAL_RUN = "instant-run-terminal";
const NOT_RESPONDING = "Chat host is not responding. The agent may still be running.";

const READY: ChatHostStatus = { state: "ready", reason: null, found: null, expected: null };
const UNREACHABLE: ChatHostStatus = { state: "unreachable", reason: null, found: null, expected: null };

interface FakeChatHost {
  status: ChatHostStatus;
  listeners: Set<(status: ChatHostStatus) => void>;
  viewListeners: Set<(event: AgentChatStateEvent) => void>;
  views: NonNullable<AgentChatRuntime["views"]> & { select: ReturnType<typeof vi.fn> };
  restartHost: ReturnType<typeof vi.fn>;
  report(status: ChatHostStatus): void;
}

function fakeChatHost(initial: ChatHostStatus): FakeChatHost {
  const host: FakeChatHost = {
    status: initial,
    listeners: new Set(),
    viewListeners: new Set(),
    views: {
      select: vi.fn(async () => {}),
      place: vi.fn(async () => {}),
      deselect: vi.fn(async () => {}),
      setOverlay: vi.fn(async () => {}),
      focus: vi.fn(async () => {}),
      close: vi.fn(async () => {}),
      subscribeState: vi.fn(async (listener: (event: AgentChatStateEvent) => void) => {
        host.viewListeners.add(listener);
        return () => host.viewListeners.delete(listener);
      }),
    },
    restartHost: vi.fn(async () => true),
    report(status) {
      host.status = status;
      for (const listener of host.listeners) listener(status);
    },
  };
  return host;
}

function hostedTicket(runId: string, title: string, endedAt: string | null) {
  return {
    __typename: "InstantRunTicket",
    user_title: null,
    agent_run_id: runId,
    title,
    started_at: "2026-12-08T09:00:00Z",
    host: "t3_thread",
    t3_thread_id: `thread-${runId}`,
    ended_at: endedAt,
    end_kind: endedAt ? "terminated" : null,
    outside_activity_at: null,
    closed_at: null,
  };
}

const TICKETS = [
  hostedTicket(LIVE_CHAT, "Draft the release notes", null),
  {
    __typename: "InstantRunTicket",
    user_title: null,
    agent_run_id: TERMINAL_RUN,
    title: "Tidy the launch prompt",
    started_at: "2026-12-08T08:00:00Z",
    host: "terminal",
    t3_thread_id: null,
    ended_at: null,
    end_kind: null,
    outside_activity_at: null,
    closed_at: null,
  },
  hostedTicket(ENDED_CHAT, "Summarize the review", "2026-12-08T09:30:00Z"),
];

/** Installs the desktop GraphQL runtime plus a fake chat host; returns the operation log. */
function installRuntime(host: FakeChatHost): RecordedGraphQlOperation[] {
  const terminalExecutor = terminalSessionReadExecutor({
    readTaskTerminalSessions: async () => [],
    readScratchTerminalSessions: async () => [],
    readTaskResumableTerminalSessions: async () => [],
    readScratchResumableTerminalSessions: async () => [],
  });
  const recorded = installDesktopGraphQlRuntime(async (document, variables) => {
    if (documentOperationName(document) === "InstantRunTickets") {
      return { tickets: TICKETS } as never;
    }
    return terminalExecutor(document, variables);
  });
  const agentChat: AgentChatRuntime = {
    endpoint: async () => (host.status.state === "ready"
      ? { origin: "http://127.0.0.1:47331", environmentId: "env-1", threads: {} }
      : null),
    subscribeHostStatus: async (listener) => {
      host.listeners.add(listener);
      listener(host.status);
      return () => host.listeners.delete(listener);
    },
    restartHost: host.restartHost,
    views: host.views,
  };
  initializeStudioRuntime({ ...studioRuntime(), agentChat });
  return recorded;
}

function liveRun(runId: string, state: RunRecord["state"]): RunRecord {
  return {
    agent_run_id: runId,
    project_id: "project-1",
    task_id: null,
    module_id: "module-1",
    agent: "claude",
    scope: "instant",
    state,
    started_at: "2026-12-08T09:00:00Z",
    updated_at: "2026-12-08T09:00:00Z",
  };
}

/** Mirrors SelectedTicket's wiring: bucket + conversation row follow selection. */
function ConversationWorkspaceHarness() {
  const selectedTaskId = useClientStore((state) => state.selectedTaskId);
  const selectedModuleId = useClientStore((state) => state.selectedModuleId);
  const conversationRunId = useSelectedInstantRunId();
  const bucket =
    selectedTaskId === TEMP_TASK_ID
      ? scratchBucketId(selectedModuleId ?? "")
      : selectedTaskId;
  return (
    <SelectedTicketContent
      bucket={bucket}
      projectId="project-1"
      moduleId={selectedModuleId}
      owner="studio"
      details={<div>Conversation details</div>}
      conversationRunId={conversationRunId}
    />
  );
}

function renderConversations() {
  return render(
    <StudioApolloProvider>
      <TasksPane />
      <ConversationWorkspaceHarness />
    </StudioApolloProvider>,
  );
}

/** The page state a fresh load starts from: nothing selected, a live-only status stream. */
function freshPage(runs: Record<string, ReturnType<typeof liveRun>>) {
  useStudioStore.setState({ selectedProjectId: "project-1" });
  useClientStore.setState({
    selectedModuleId: "module-1",
    selectedTaskId: TEMP_TASK_ID,
    workspaceSelection: { kind: "task" },
    storySearchQuery: "",
    focusedPane: "tasks",
    sidebarVisible: true,
    workspaces: {
      [scratchBucketId("module-1")]: { active: "details", activeDocId: null, closedDocIds: [] },
    },
    activeByTask: {},
  });
  useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
  useModalStore.setState({ modalStack: [] });
  useAgentStatusStore.setState({
    projectId: "project-1",
    runs,
    automationAttempts: {},
    automationByTask: {},
  });
  seedModuleLinks([{ id: "link-1", moduleId: "module-1", path: "/repos/ticketry" }]);
  seedModuleOpenFixture("module-1", []);
}

const ENDING_OPERATIONS = new Set(["EndChatConversation", "AcknowledgeChatOutsideActivity"]);

describe("overhaul acceptance — supervised chat host", () => {
  beforeEach(() => {
    resetChatHostStatusForTests();
    window.history.replaceState({}, "", "/");
  });

  afterEach(async () => {
    cleanup();
    resetChatHostStatusForTests();
    await resetStudioApolloClient();
  });

  it("[overhaul-924] says the host is not responding, keeps the badge and ends nothing until the host is Ready", async () => {
    const host = fakeChatHost(UNREACHABLE);
    const recorded = installRuntime(host);
    freshPage({ [LIVE_CHAT]: liveRun(LIVE_CHAT, "working") });
    renderConversations();

    const row = await screen.findByRole("treeitem", { name: /Draft the release notes/ });
    fireEvent.click(row);
    await waitFor(() => expect(row).toHaveAttribute("aria-selected", "true"));

    const message = await screen.findByTestId("agent-chat-state");
    expect(message).toHaveAttribute("data-state", "host-unreachable");
    expect(message).toHaveTextContent(NOT_RESPONDING);
    const body = screen.getByTestId("agent-chat-body");
    expect(body).toHaveAttribute("data-run-id", LIVE_CHAT);
    expect(within(body).getByRole("button", { name: "Retry" })).toBeInTheDocument();

    // The run keeps its last lifecycle state on its row and on its tab.
    expect(within(row).getByLabelText("Agent is actively working")).toBeInTheDocument();
    const tab = screen.getByRole("tab", { selected: true });
    expect(within(tab).getByLabelText("Agent is actively working")).toBeInTheDocument();
    expect(within(row).queryByText("Ended")).toBeNull();

    // Retry reopens the chat; it never ends the run or restarts anything by itself.
    fireEvent.click(within(body).getByRole("button", { name: "Retry" }));
    await act(async () => {});
    expect(recorded.filter((operation) => ENDING_OPERATIONS.has(operation.operationName))).toEqual([]);
    expect(host.restartHost).not.toHaveBeenCalled();

    // The host comes back: the message goes and the chat is selected again.
    act(() => host.report(READY));
    await waitFor(() => expect(screen.queryByText(NOT_RESPONDING)).toBeNull());
    await waitFor(() => expect(host.views.select).toHaveBeenCalledWith(LIVE_CHAT, expect.any(Number)));
    expect(within(row).getByLabelText("Agent is actively working")).toBeInTheDocument();
    expect(recorded.filter((operation) => ENDING_OPERATIONS.has(operation.operationName))).toEqual([]);
  });

  it("[overhaul-925] keeps an ended chat listed after the live ones and reopens it readable after a reload", async () => {
    const host = fakeChatHost(READY);
    installRuntime(host);
    freshPage({
      [LIVE_CHAT]: liveRun(LIVE_CHAT, "working"),
      [TERMINAL_RUN]: liveRun(TERMINAL_RUN, "needs_input"),
    });
    let page = renderConversations();

    const listed = async () => {
      const ended = await screen.findByRole("treeitem", { name: /Summarize the review/ });
      const rows = screen.getAllByRole("treeitem");
      expect(rows.at(-1)).toBe(ended);
      expect(rows.indexOf(screen.getByRole("treeitem", { name: /Draft the release notes/ })))
        .toBeLessThan(rows.indexOf(ended));
      expect(ended.querySelector("[data-conversation-ended]")).toHaveTextContent("Ended");
      return ended;
    };
    // Opens the ended chat from its row, unless the page restored it already.
    const reopens = async (row: HTMLElement) => {
      if (row.getAttribute("aria-selected") !== "true") fireEvent.click(row);
      await waitFor(() => expect(row).toHaveAttribute("aria-selected", "true"));
      const body = await screen.findByTestId("agent-chat-body");
      expect(body).toHaveAttribute("data-run-id", ENDED_CHAT);
      await waitFor(() => expect(host.views.select).toHaveBeenCalledWith(ENDED_CHAT, expect.any(Number)));
      // Readable: no host or end message covers it, and it offers no End.
      expect(within(body).queryByRole("button")).toBeNull();
      expect(within(row).queryByRole("button", { name: /^End chat/ })).toBeNull();
    };

    host.views.select.mockClear();
    await reopens(await listed());

    // Reload: a new page, a new cache and a live-only status stream.
    page.unmount();
    await resetStudioApolloClient();
    resetChatHostStatusForTests();
    freshPage({ [LIVE_CHAT]: liveRun(LIVE_CHAT, "working") });
    host.views.select.mockClear();
    page = renderConversations();

    await reopens(await listed());
    page.unmount();
  });
});

it("[overhaul-958] names an unreachable owning Mac, opens a remote version mismatch externally and recovers the selected view when compatible", async () => {
  const host = fakeChatHost(READY);
  installRuntime(host);
  const runtime = studioRuntime();
  const openInT3 = vi.fn(async (_runId: string) => {});
  initializeStudioRuntime({
    ...runtime,
    agentChat: { ...runtime.agentChat!, remoteViews: { ...host.views, openInT3 } },
  });
  const id = "board:mini:unsupported-version-run";
  render(<ChatTabBody runId={id} selected hosted remoteMacName="Mini" />);
  await waitFor(() => expect(host.views.select).toHaveBeenCalledWith(id, expect.any(Number)));
  const selection = host.views.select.mock.calls.at(-1)![1] as number;
  const send = (state: AgentChatStateEvent["state"]) => act(() => {
    for (const listener of host.viewListeners) listener({ runId: id, selection, state });
  });
  send("host-unreachable");
  expect(screen.getByTestId("agent-chat-state"))
    .toHaveTextContent("Ticketry can’t reach Mini. The chat may still be running there.");
  expect(screen.getByTestId("agent-chat-state")).not.toHaveTextContent(/chat host/i);
  expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
  send("remote-version-mismatch-no-external");
  expect(screen.getByTestId("agent-chat-state")).toHaveTextContent("T3 Code on Mini");
  expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Open in T3 Code" })).not.toBeInTheDocument();
  send("remote-version-mismatch");
  expect(screen.getByTestId("agent-chat-state")).toHaveTextContent("This version of Ticketry can’t display the chat from T3 Code on Mini.");
  expect(screen.queryByTestId("agent-chat-skeleton")).not.toBeInTheDocument();
  expect(host.views.focus).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Open in T3 Code" }));
  expect(openInT3).toHaveBeenCalledTimes(1);
  expect(openInT3).toHaveBeenCalledWith(id);

  // jsdom runs no desktop host. The trigger itself (the native re-check that
  // mounts this same selection once the owning Mac is compatible) is proven in
  // Rust: agent_chat/remote_chat_app_tests.rs. This case covers the page's
  // half of that contract. While the mismatch shows, the page keeps the
  // selection open (no deselect, no second select), because a deselect would
  // end the native recovery. It then draws the host's Loading and Live for the
  // same selection with no action from the person.
  expect(host.views.deselect).not.toHaveBeenCalled();
  const owningMacTurnsCompatible = () => {
    // What the desktop recovery does while its selection still waits.
    if (vi.mocked(host.views.deselect).mock.calls.length > 0 || host.views.select.mock.calls.length !== 1) return;
    send("loading");
    expect(screen.queryByRole("button", { name: "Open in T3 Code" })).not.toBeInTheDocument();
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    send("live");
  };
  owningMacTurnsCompatible();
  expect(screen.queryByRole("button", { name: "Open in T3 Code" })).not.toBeInTheDocument();
  expect(screen.queryByTestId("agent-chat-skeleton")).not.toBeInTheDocument();
  expect(host.views.select).toHaveBeenCalledTimes(1);
  expect(host.views.deselect).not.toHaveBeenCalled();
  expect(host.views.focus).toHaveBeenCalledTimes(1);
  expect(host.views.focus).toHaveBeenCalledWith(id);

  // A state for an older selection, arriving late, changes nothing.
  act(() => {
    for (const listener of host.viewListeners) {
      listener({ runId: id, selection: selection - 1, state: "remote-version-mismatch" });
    }
  });
  expect(screen.queryByRole("button", { name: "Open in T3 Code" })).not.toBeInTheDocument();
});
