import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SelectedTicketContent } from "../app/shell/ticket-workspace/selected-ticket/SelectedTicketContent";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import { useTerminalStore, type SessionMeta } from "../features/agents/terminal";
import { GeneratedWorkTrackerWorkItemFieldsFragmentDoc } from "../features/work-items/generated/workItems.documents";
import type { WorkspaceTabIdentity } from "../features/workspace-tabs/types";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { compactWorktrackerId } from "../shared/api/generatedWorktracker";
import { studioApolloClient } from "../shared/apollo/client";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../state/clientStore";
import { installDesktopGraphQlRuntime, terminalSessionReadExecutor } from "./desktopGraphQlRuntime";
import { seedModuleOpenFixture } from "./projectOpenFixture";
import { workItem } from "./seam";
import { beginDrag, dropOn, visibleTabNames, workspaceTab } from "./workspaceTabDragFixture";

/*
 * Ticket #3942: a ticket's Chat tab moves like a terminal tab. Dragging it
 * saves `chat:<runId>` in the ticket's tab order, and a saved order puts it
 * back where it was dropped.
 */

const WORK_ITEM_ID = "3a6f9e52-6c1d-4f43-9f0e-1f1d2c3b4a59";
const CHAT = "Chat for Story";

const documentRegistry = vi.hoisted(() => ({
  listTaskDocuments: vi.fn(),
  listScratchDocuments: vi.fn(),
}));
const saves = vi.hoisted(() => vi.fn());

vi.mock("../features/documents/documentRegistry", () => documentRegistry);
vi.mock(
  "../features/task-workspace/terminals/SelectedTicketTerminal",
  () => ({ SelectedTicketTerminal: () => <div /> }),
);

const terminalReads = {
  readTaskTerminalSessions: vi.fn(),
  readScratchTerminalSessions: vi.fn(),
  readTaskResumableTerminalSessions: vi.fn(),
  readScratchResumableTerminalSessions: vi.fn(),
};

const terminal: SessionMeta = {
  sessionId: "viewer-1", taskId: WORK_ITEM_ID, projectId: "project-1", moduleId: "module-1",
  agent: "codex", status: "ready", transport: "ready", isPlanning: false, isInstant: false,
  initialPrompt: null, agentRunId: "run-1",
};

function run(agentRunId: string, host?: "t3_thread") {
  return {
    agent_run_id: agentRunId, task_id: WORK_ITEM_ID, module_id: "module-1", agent: "codex",
    scope: "task" as const, state: "working" as const, ...(host ? { host } : {}),
    started_at: "2026-12-18T12:00:00Z", updated_at: "2026-12-18T12:00:00Z",
  };
}

function savedIssue(order: readonly WorkspaceTabIdentity[]) {
  const row = studioApolloClient().readFragment({
    fragment: GeneratedWorkTrackerWorkItemFieldsFragmentDoc,
    from: { __typename: "WorktrackerIssue", id: compactWorktrackerId(WORK_ITEM_ID) },
    optimistic: false,
  });
  if (!row) throw new Error("Workspace fixture row is missing.");
  return { ...row, workspace_tab_order: order };
}

function installRuntime(): void {
  const terminalExecutor = terminalSessionReadExecutor(terminalReads);
  const none = { __typename: "AgentRunsConnection", nodes: [] };
  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "TaskChatRuns") {
      return { ended: none, reopened: none, closed: none, latest: none } as never;
    }
    if (operation === "WorktreeStatus") return { worktree_status: null } as never;
    if (operation === "CurrentWorktrees") {
      return { worktrees: { __typename: "WorktreeConnection", nodes: [] } } as never;
    }
    if (operation === "UpdateWorkTrackerWorkspaceTabOrder") {
      const order = (variables as { workspaceTabOrder: WorkspaceTabIdentity[] }).workspaceTabOrder;
      return { update_work_item: savedIssue(await saves(order)) } as never;
    }
    return terminalExecutor(document, variables);
  });
}

function seedSavedOrder(order: readonly WorkspaceTabIdentity[]): void {
  seedModuleOpenFixture("module-1", [workItem({ id: WORK_ITEM_ID })]);
  studioApolloClient().cache.modify({
    id: studioApolloClient().cache.identify({
      __typename: "WorktrackerIssue", id: compactWorktrackerId(WORK_ITEM_ID),
    }),
    fields: { workspaceTabOrder: () => order },
  });
}

function mountWorkspace() {
  return render(
    <StudioApolloProvider>
      <SelectedTicketContent bucket={WORK_ITEM_ID} projectId="project-1" moduleId="module-1"
        owner="studio" details={<div>Issue details</div>} />
    </StudioApolloProvider>,
  );
}

describe("a ticket's Chat tab in the saved tab order (#3942)", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    installRuntime();
    Element.prototype.scrollIntoView = vi.fn();
    documentRegistry.listTaskDocuments.mockResolvedValue([
      { id: "design", rel_path: "DESIGN.md", content_digest: null },
    ]);
    documentRegistry.listScratchDocuments.mockResolvedValue([]);
    terminalReads.readTaskTerminalSessions.mockResolvedValue([{
      agent_run_id: "run-1", created_at: "2026-12-18T12:00:00Z", launch_state: null, launch_model: null,
    }]);
    terminalReads.readScratchTerminalSessions.mockResolvedValue([]);
    terminalReads.readTaskResumableTerminalSessions.mockResolvedValue([]);
    terminalReads.readScratchResumableTerminalSessions.mockResolvedValue([]);
    saves.mockImplementation(async (order) => order);
    useClientStore.setState({ sidebarVisible: true, workspaces: {}, activeByTask: {}, toasts: [] });
    useTerminalStore.setState({
      sessions: { "viewer-1": terminal }, sessionByRun: { "run-1": "viewer-1" },
    });
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: { "run-1": run("run-1"), "chat-1": run("chat-1", "t3_thread") },
      automationAttempts: {}, automationByTask: {},
    });
  });

  it("drags the Chat tab before Details and saves it there", async () => {
    seedSavedOrder([
      { kind: "details" },
      { kind: "doc", id: "design" },
      { kind: "terminal", id: "run-1" },
      { kind: "chat", id: "chat-1" },
    ]);
    mountWorkspace();
    await waitFor(() => expect(visibleTabNames()).toEqual(["Details", "DESIGN", "codex terminal", CHAT]));
    await waitFor(() => expect(workspaceTab(CHAT)).toHaveAttribute("draggable", "true"));

    const moved = beginDrag(CHAT, "Details", "near");
    expect(screen.getByTestId("workspace-tab-drop-seam")).toHaveAttribute("data-drop-intent", "near");
    dropOn("Details", moved);
    // The drag's trailing click neither selects nor closes the chat.
    fireEvent.click(workspaceTab(CHAT), { detail: 1 });

    await waitFor(() => expect(saves).toHaveBeenCalledWith([
      { kind: "chat", id: "chat-1" },
      { kind: "details" },
      { kind: "doc", id: "design" },
      { kind: "terminal", id: "run-1" },
    ]));
    await waitFor(() => expect(visibleTabNames()).toEqual([CHAT, "Details", "DESIGN", "codex terminal"]));
    expect(workspaceTab(CHAT)).toHaveAttribute("aria-selected", "false");
  });

  it("takes a drop: a terminal tab dragged onto the Chat tab's far edge lands after it", async () => {
    seedSavedOrder([
      { kind: "details" },
      { kind: "terminal", id: "run-1" },
      { kind: "chat", id: "chat-1" },
      { kind: "doc", id: "design" },
    ]);
    mountWorkspace();
    await waitFor(() => expect(visibleTabNames()).toEqual(["Details", "codex terminal", CHAT, "DESIGN"]));
    await waitFor(() => expect(workspaceTab(CHAT)).toHaveAttribute("draggable", "true"));

    const moved = beginDrag("codex terminal", CHAT, "far");
    expect(screen.getByTestId("workspace-tab-drop-seam")).toHaveAttribute("data-drop-intent", "far");
    dropOn(CHAT, moved);

    await waitFor(() => expect(saves).toHaveBeenCalledWith([
      { kind: "details" },
      { kind: "chat", id: "chat-1" },
      { kind: "terminal", id: "run-1" },
      { kind: "doc", id: "design" },
    ]));
  });

  it("appends a new Chat tab to the saved order, as a new terminal tab is", async () => {
    seedSavedOrder([
      { kind: "details" },
      { kind: "doc", id: "design" },
      { kind: "terminal", id: "run-1" },
    ]);
    mountWorkspace();
    await waitFor(() => expect(visibleTabNames()).toEqual(["Details", "DESIGN", "codex terminal", CHAT]));
    await waitFor(() => expect(saves).toHaveBeenCalledWith([
      { kind: "details" },
      { kind: "doc", id: "design" },
      { kind: "terminal", id: "run-1" },
      { kind: "chat", id: "chat-1" },
    ]));
  });
});
