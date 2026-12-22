import { act, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  scratchBucketId,
  useTerminalStore,
  type InstantRunTicket,
  type SessionMeta,
} from "../../agents/terminal";
import { useClientStore } from "../../../state/clientStore";
import {
  readStudioWorkspaceTarget,
  rememberStudioWorkspaceTarget,
} from "../../workspace-state/studioWorkspaceTarget";
import { selectChatTab } from "../../workspace-state/selectChatTab";
import { useChatTargetRestoration } from "./useChatTargetRestoration";
import { useStudioWorkspaceRestoration } from "./useStudioWorkspaceRestoration";

const read = vi.hoisted(() => ({
  tickets: [] as InstantRunTicket[],
  resolved: false,
}));

vi.mock("../../agents/terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../agents/terminal")>()),
  instantRunTicketFor: (runId: string) =>
    read.tickets.find((ticket) => ticket.agentRunId === runId) ?? null,
  useInstantRunTicketsRead: () => ({ tickets: read.tickets, resolved: read.resolved }),
}));

const BUCKET = scratchBucketId("module-1");
const NO_RUNS: ReadonlySet<string> = new Set();

function hostedTicket(runId: string): InstantRunTicket {
  return {
    agentRunId: runId, title: "Chat", startedAt: "2026-12-08T00:00:00Z", host: "t3_thread",
    t3ThreadId: "thread", endedAt: null, endKind: null, outsideActivityAt: null,
    closedAt: null,
    closedBy: null,
  };
}

function devSession(runId: string, sessionId: string): SessionMeta {
  return {
    sessionId, taskId: null, projectId: "project-1", moduleId: "module-1", agent: "codex",
    status: "ready", transport: "ready", isPlanning: false, isInstant: true,
    initialPrompt: null, agentRunId: runId,
  };
}

function Workspace({ explicitRunId = null, runsResolved = true }: {
  explicitRunId?: string | null;
  runsResolved?: boolean;
}) {
  const requestedSurfaceRef = useRef(null);
  const requestedTerminalRef = useRef<string | null>(null);
  const rememberPendingTerminalRef = useRef(null);
  const setActive = useClientStore((state) => state.setActive);
  const restoration = useStudioWorkspaceRestoration({
    bucket: BUCKET, projectId: "project-1", moduleId: "module-1", owner: "studio", setActive,
    requestedSurfaceRef, requestedTerminalRef, rememberPendingTerminalRef,
    excludedRunIds: NO_RUNS, workspaceActive: true, explicitTerminalRunId: explicitRunId,
  });
  useChatTargetRestoration({
    bucket: BUCKET, projectId: "project-1", moduleId: "module-1", owner: "studio", runsResolved,
    restorationEntry: restoration.restorationEntry,
    restoreRequestRef: restoration.restoreRequestRef,
    restoreGenerationRef: restoration.restoreGenerationRef,
    isCurrentRestoration: restoration.isCurrentRestoration,
    restoreTerminalTarget: restoration.restoreTerminalTarget,
  });
  return null;
}

const workspace = () => useClientStore.getState().workspaces[BUCKET];

describe("restoring a saved chat target", () => {
  beforeEach(() => {
    read.tickets = [];
    read.resolved = false;
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useClientStore.setState({ workspaces: {}, activeByTask: {} });
  });

  afterEach(() => localStorage.clear());

  it("shows a hosted chat that is already listed at once", () => {
    read.tickets = [hostedTicket("chat-1")];
    rememberStudioWorkspaceTarget(BUCKET, { kind: "chat", agentRunId: "chat-1" });
    render(<Workspace />);
    expect(workspace()).toMatchObject({ active: "chat", activeChatRunId: "chat-1" });
  });

  it("waits on Details for the Conversations read, then shows the chat it lists", () => {
    rememberStudioWorkspaceTarget(BUCKET, { kind: "chat", agentRunId: "chat-1" });
    const view = render(<Workspace />);
    expect(workspace()?.active).toBe("details");
    read.tickets = [hostedTicket("chat-1")];
    read.resolved = true;
    view.rerender(<Workspace />);
    expect(workspace()).toMatchObject({ active: "chat", activeChatRunId: "chat-1" });
  });

  it("lands on Details, and saves Details, when the read no longer lists the chat", () => {
    rememberStudioWorkspaceTarget(BUCKET, { kind: "chat", agentRunId: "gone-1" });
    const view = render(<Workspace />);
    read.resolved = true;
    view.rerender(<Workspace />);
    expect(workspace()?.active).toBe("details");
    expect(workspace()?.activeChatRunId ?? null).toBeNull();
    expect(readStudioWorkspaceTarget(BUCKET)).toEqual({ kind: "details" });
  });

  it("lands an old development-chat target on that run's own terminal once it is projected", () => {
    useTerminalStore.setState({
      sessions: { "session-b": devSession("run-b", "session-b") },
      sessionByRun: { "run-b": "session-b" },
    });
    useClientStore.setState({ activeByTask: { [BUCKET]: "session-a" } });
    rememberStudioWorkspaceTarget(BUCKET, { kind: "chat", agentRunId: "run-b" });
    const view = render(<Workspace />);
    read.resolved = true;
    view.rerender(<Workspace />);
    expect(workspace()?.active).toBe("terminal");
    expect(useClientStore.getState().activeByTask[BUCKET]).toBe("session-b");
    expect(readStudioWorkspaceTarget(BUCKET)).toEqual({ kind: "terminal", agentRunId: "run-b" });
  });

  it("leaves a chat entered from its row as it was shown, previewed or not", () => {
    read.tickets = [hostedTicket("chat-1")];
    act(() => useClientStore.getState().selectChatRun(BUCKET, "chat-1", { preview: true }));
    render(<Workspace explicitRunId="chat-1" />);
    expect(workspace()).toMatchObject({ active: "chat", activeChatRunId: "chat-1", chatPreview: true });
    expect(readStudioWorkspaceTarget(BUCKET)).toEqual({ kind: "chat", agentRunId: "chat-1" });
  });
});

describe("selecting a chat tab", () => {
  afterEach(() => localStorage.clear());

  it("saves a development chat as its run's terminal and a hosted chat as itself", () => {
    selectChatTab({ bucket: BUCKET, owner: "studio", runId: "run-b", sessionId: "session-b" });
    expect(readStudioWorkspaceTarget(BUCKET)).toEqual({ kind: "terminal", agentRunId: "run-b" });
    selectChatTab({ bucket: BUCKET, owner: "studio", runId: "chat-1", sessionId: null });
    expect(readStudioWorkspaceTarget(BUCKET)).toEqual({ kind: "chat", agentRunId: "chat-1" });
  });

  it("opens a previewed chat when its tab is selected (a click on the tab, or Right)", () => {
    useClientStore.getState().selectChatRun(BUCKET, "chat-1", { preview: true });
    selectChatTab({ bucket: BUCKET, owner: "studio", runId: "chat-1", sessionId: null });
    expect(workspace()).toMatchObject({ activeChatRunId: "chat-1", chatPreview: false });
  });
});
