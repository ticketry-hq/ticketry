import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ModalHost, useModalStore } from "../app/modal";
import { useGlobalKeymap } from "../app/navigation/useGlobalKeymap";
import { SelectedTicketContent } from "../app/shell/ticket-workspace/selected-ticket/SelectedTicketContent";
import { SelectedTicket } from "../app/shell/ticket-workspace/selected-ticket/SelectedTicket";
import { TasksPane } from "../app/shell/ticket-workspace/tasks/TasksPane";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import { applyRunStatusFrame } from "../features/agents/status/stream/runStatusHolding";
import { lifecycleStatusFrame } from "../features/agents/status/testing/durableStatusFrames";
import { useSelectedInstantRunId } from "../app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation";
import {
  refreshTerminalHoldings,
  scratchBucketId,
  useTerminalStore,
  type SessionMeta,
} from "../features/agents/terminal";
import { modalOcclusionActive } from "../features/agents/terminal/internal/modalOcclusion";
import { TEMP_TASK_ID } from "../features/agents/types";
import { seedModuleLinks } from "../features/module-links";
import { setStatesSorted } from "../features/projects";
import { useStudioStore } from "../features/projects/store";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { FoundationGraphQlError } from "../shared/apollo/errorLink";
import { useClientStore } from "../state/clientStore";
import {
  installDesktopGraphQlRuntime,
  terminalSessionReadExecutor,
} from "./desktopGraphQlRuntime";
import { projectOpenFixture, seedModuleOpenFixture } from "./projectOpenFixture";
import { workItem } from "./seam";

function ConversationKeymapHarness() {
  useGlobalKeymap([{ kind: "scratch", moduleId: "module-1" }]);
  return null;
}

vi.mock(
  "../features/task-workspace/terminals/selectedTicketTerminalLoader",
  () => ({
    loadSelectedTicketTerminal: async () => {},
    LazySelectedTicketTerminal: () => (
      <div data-testid="selected-conversation-terminal" tabIndex={0} />
    ),
  }),
);

vi.mock(
  "../app/shell/ticket-workspace/selected-ticket/details/SelectedTicketDetails",
  () => ({ SelectedTicketDetails: () => <div>Selected work item details</div> }),
);

const emptyTerminalReads = {
  readTaskTerminalSessions: async () => [],
  readScratchTerminalSessions: async () => [],
  readTaskResumableTerminalSessions: async () => [],
  readScratchResumableTerminalSessions: async () => [],
};

function instantSession(
  sessionId: string,
  runId: string,
): SessionMeta {
  return {
    sessionId,
    taskId: null,
    projectId: "project-1",
    moduleId: "module-1",
    agent: "codex",
    status: "ready",
    transport: "ready",
    isPlanning: false,
    isInstant: true,
    initialPrompt: null,
    agentRunId: runId,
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

describe("overhaul acceptance — Conversations", () => {
  beforeEach(() => {
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      if (documentOperationName(document) === "InstantRunTickets") {
        return {
          tickets: [
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-2",
              title: "Tighten the launch prompt",
              started_at: "2026-08-30T11:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-1",
              title: "Itemize temporary chats",
              started_at: "2026-08-30T10:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
          ],
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    useStudioStore.setState({ selectedProjectId: "project-1" });
    const bucket = scratchBucketId("module-1");
    useClientStore.setState({
      selectedModuleId: "module-1",
      selectedTaskId: TEMP_TASK_ID,
      workspaceSelection: { kind: "task" },
      storySearchQuery: "",
      focusedPane: "tasks",
      sidebarVisible: true,
      workspaces: {
        [bucket]: { active: "details", activeDocId: null, closedDocIds: [] },
      },
      activeByTask: {},
    });
    useTerminalStore.setState({
      sessions: {
        "session-1": instantSession("session-1", "instant-run-1"),
        "session-2": instantSession("session-2", "instant-run-2"),
      },
      sessionByRun: {
        "instant-run-1": "session-1",
        "instant-run-2": "session-2",
      },
    });
    useModalStore.setState({ modalStack: [] });
    seedModuleLinks([
      { id: "link-1", moduleId: "module-1", path: "/repos/ticketry" },
    ]);
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {
        "instant-run-1": {
          agent_run_id: "instant-run-1",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "instant",
          state: "working",
          started_at: "2026-08-30T10:00:00Z",
          updated_at: "2026-08-30T10:00:00Z",
        },
        "instant-run-2": {
          agent_run_id: "instant-run-2",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "instant",
          state: "needs_input",
          started_at: "2026-08-30T11:00:00Z",
          updated_at: "2026-08-30T11:00:00Z",
        },
        "plan-run": {
          agent_run_id: "plan-run",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "plan",
          state: "working",
          started_at: "2026-08-30T09:00:00Z",
          updated_at: "2026-08-30T09:00:00Z",
        },
      },
      automationAttempts: {},
      automationByTask: {},
    });
    seedModuleOpenFixture("module-1", []);
  });

  it("[overhaul-202] replaces Scratch with Conversations and selects each conversation's exact terminal", async () => {
    render(
      <StudioApolloProvider>
        <TasksPane />
        <ConversationWorkspaceHarness />
      </StudioApolloProvider>,
    );

    const conversationsHeader = await screen.findByRole("button", {
      name: "Collapse Conversations",
    });
    const newConversation = screen.getByRole("treeitem", { name: /New conversation/ });
    const needsInputRow = screen.getByRole("treeitem", {
      name: /Tighten the launch prompt/,
    });
    const workingRow = screen.getByRole("treeitem", {
      name: /Itemize temporary chats/,
    });
    expect(conversationsHeader).toHaveTextContent("Conversations2");
    expect(screen.getAllByRole("treeitem")).toEqual([
      newConversation,
      needsInputRow,
      workingRow,
    ]);
    expect(screen.queryByRole("button", { name: "Collapse Scratch" })).toBeNull();
    expect(newConversation).toBeVisible();

    expect(within(needsInputRow).getByLabelText("Agent is waiting for your input"))
      .toBeInTheDocument();
    expect(within(workingRow).getByLabelText("Agent is actively working"))
      .toBeInTheDocument();

    fireEvent.click(workingRow);
    const bucket = scratchBucketId("module-1");
    await waitFor(() => expect(workingRow).toHaveAttribute("aria-selected", "true"));
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-1");

    fireEvent.click(needsInputRow);

    await waitFor(() => expect(needsInputRow).toHaveAttribute("aria-selected", "true"));
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-2");
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("terminal");
    await waitFor(() => expect(screen.getAllByRole("tab")).toHaveLength(1));
    const idleTab = screen.getByRole("tab");
    expect(idleTab).toHaveAccessibleName(/codex terminal/i);
    expect(
      within(needsInputRow).getByLabelText("Agent is waiting for your input"),
    ).toBeVisible();
    expect(
      within(idleTab).getByLabelText("Agent is waiting for your input"),
    ).toHaveTextContent("Needs input");
    expect(
      within(needsInputRow).queryByLabelText("Agent is actively working"),
    ).toBeNull();

    act(() => {
      applyRunStatusFrame(lifecycleStatusFrame({
        projectId: "project-1",
        agentRunId: "instant-run-2",
        state: "working",
        at: "2026-08-30T11:01:00Z",
      }));
    });

    await waitFor(() => {
      expect(
        within(needsInputRow).getByLabelText("Agent is actively working"),
      ).toBeVisible();
      expect(
        within(idleTab).getByLabelText("Agent is actively working"),
      ).toHaveTextContent("Working");
    });
    expect(
      within(idleTab).queryByLabelText("Agent is waiting for your input"),
    ).toBeNull();
  });

  it("[overhaul-311] isolates reactive lifecycle badges by run and module", async () => {
    render(
      <StudioApolloProvider>
        <TasksPane />
      </StudioApolloProvider>,
    );

    const conversationsHeader = await screen.findByRole("button", {
      name: "Collapse Conversations",
    });
    const newConversation = screen.getByRole("treeitem", { name: /New conversation/ });
    const needsInputRow = screen.getByRole("treeitem", {
      name: /Tighten the launch prompt/,
    });
    const workingRow = screen.getByRole("treeitem", {
      name: /Itemize temporary chats/,
    });
    const eligibleStates = [
      ["starting", "Agent session is starting up"],
      ["working", "Agent is actively working"],
      ["permission_required", "A permission decision is pending"],
      ["reconnecting", "Reconnecting to the terminal session"],
      ["needs_input", "Agent is waiting for your input"],
      ["turn_complete", "Agent finished its turn and is awaiting you"],
      ["error", "Agent session reported an error"],
      ["stalled", "Terminal output has not changed for 60 seconds (the session is still live)"],
      ["quiet", "No recent activity (heuristic — not a confirmed completion)"],
    ] as const;
    const lifecycleDescriptions = [
      ...eligibleStates.map(([, description]) => description),
      "Agent session has exited",
      "The backend terminal session could not be found",
    ];
    const expectNoLifecycleBadge = (element: HTMLElement) => {
      for (const description of lifecycleDescriptions) {
        expect(within(element).queryByLabelText(description)).toBeNull();
      }
    };

    expectNoLifecycleBadge(conversationsHeader);
    expectNoLifecycleBadge(newConversation);
    const needsInputBadge = within(needsInputRow).getByLabelText(
      "Agent is waiting for your input",
    );
    const workingBadge = within(workingRow).getByLabelText(
      "Agent is actively working",
    );
    expect(within(needsInputBadge).getByText("1")).toBeVisible();
    expect(within(workingBadge).getByText("1")).toBeVisible();

    act(() => useAgentStatusStore.getState().upsertRun({
      agent_run_id: "other-module-run",
      project_id: "project-1",
      task_id: null,
      module_id: "module-2",
      agent: "codex",
      scope: "instant",
      state: "error",
      started_at: "2026-08-30T12:00:00Z",
      updated_at: "2026-08-30T12:00:00Z",
    }));
    expect(screen.queryByLabelText("Agent session reported an error")).toBeNull();

    for (const [state, description] of eligibleStates) {
      act(() => {
        const status = useAgentStatusStore.getState();
        status.upsertRun({
          ...status.runs["instant-run-2"],
          state: state === "stalled" ? "quiet" : state,
          effective_state: state,
          updated_at: new Date(
            Date.parse(status.runs["instant-run-2"].updated_at) + 1_000,
          ).toISOString(),
        });
      });
      await waitFor(() => {
        expect(within(needsInputRow).getByLabelText(description)).toBeInTheDocument();
        expect(within(workingRow).getByLabelText("Agent is actively working"))
          .toBeInTheDocument();
      });
    }

    for (const state of ["unknown", "exited", "lost"] as const) {
      act(() => {
        const status = useAgentStatusStore.getState();
        status.upsertRun({
          ...status.runs["instant-run-2"],
          state,
          effective_state: state,
          updated_at: new Date(
            Date.parse(status.runs["instant-run-2"].updated_at) + 1_000,
          ).toISOString(),
        });
      });
      await waitFor(() => expectNoLifecycleBadge(needsInputRow));
    }

    act(() => {
      const { ["instant-run-2"]: _absent, ...runs } = useAgentStatusStore.getState().runs;
      useAgentStatusStore.setState({ runs });
    });
    await waitFor(() => expectNoLifecycleBadge(needsInputRow));
  });

  it("[overhaul-312] configures Conversations from its heading with no chats", async () => {
    const operations: string[] = [];
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operation = documentOperationName(document);
      operations.push(operation);
      if (operation === "InstantRunTickets") {
        return { tickets: [] } as never;
      }
      if (operation === "LoadInstantLaunchSetting") {
        return {
          instant_launch_setting: {
            __typename: "KeybindingSetting",
            scope: "host",
            key: "instant_launch",
            value: { initial_prompt: "Keep changes focused.", auto_close: true },
            updated_at: "2026-09-16T10:00:00Z",
          },
        } as never;
      }
      if (operation === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    const bucket = scratchBucketId("module-1");
    useClientStore.setState({
      activeByTask: { [bucket]: "session-2" },
      workspaces: {
        [bucket]: { active: "terminal", activeDocId: null, closedDocIds: [] },
      },
    });

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    const configure = await screen.findByRole("button", {
      name: "Configure Conversations",
    });
    fireEvent.click(configure);

    const panel = await screen.findByRole("region", {
      name: "Conversation configuration",
    });
    expect(panel).toHaveAttribute("data-native-terminal-overlay");
    const prompt = within(panel).getByRole("textbox", {
      name: "Conversation starter prompt",
    });
    expect(prompt).toHaveValue("Keep changes focused.");
    await waitFor(() => expect(prompt).toHaveFocus());
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("terminal");
    expect(useTerminalStore.getState().sessionByRun).toEqual({
      "instant-run-1": "session-1",
      "instant-run-2": "session-2",
    });
    expect(screen.queryByRole("dialog", { name: "Studio settings" })).toBeNull();
    expect(operations).not.toContain("UpdateInstantLaunchSetting");

    fireEvent.click(within(panel).getByRole("button", {
      name: "Close Conversation configuration",
    }));

    await waitFor(() => expect(screen.queryByRole("region", {
      name: "Conversation configuration",
    })).toBeNull());
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("terminal");
    expect(operations).not.toContain("UpdateInstantLaunchSetting");
    // This fixture substitutes the terminal renderer. Native and fallback
    // return focus are covered by the rendered workspace terminal-focus suite.
    expect(useClientStore.getState().workspaceSelection).toEqual({ kind: "task" });
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-2");

    fireEvent.click(configure);
    await screen.findByRole("region", { name: "Conversation configuration" });
    fireEvent.click(configure);
    await waitFor(() => expect(screen.queryByRole("region", {
      name: "Conversation configuration",
    })).toBeNull());
    expect(useClientStore.getState().workspaceSelection).toEqual({ kind: "task" });
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-2");
  });

  it("[overhaul-406] exits Conversation configuration through workspace navigation", async () => {
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    const otherProject = projectOpenFixture({
      id: "project-2",
      name: "Other project",
      slug: "OTHER",
      description: "",
    }, []);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operation = documentOperationName(document);
      if (operation === "WorkTrackerProjectOpen") {
        return otherProject.data as never;
      }
      if (operation === "InstantRunTickets") {
        return {
          tickets: [
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-2",
              title: "Tighten the launch prompt",
              started_at: "2026-08-30T11:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-1",
              title: "Itemize temporary chats",
              started_at: "2026-08-30T10:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
          ],
        } as never;
      }
      if (
        operation === "WorkTrackerModuleOpen" &&
        (variables as { moduleId?: string }).moduleId === "module-2"
      ) {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    seedModuleOpenFixture("module-1", [workItem({
      id: "story-1",
      name: "Navigation target",
    })]);
    setStatesSorted("project-1", [{
      id: "state-1",
      name: "Ideas",
      group: "backlog",
      color: null,
      sort_order: 0,
      is_protected: false,
    }]);

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    const configure = await screen.findByRole("button", {
      name: "Configure Conversations",
    });
    const openConfiguration = async () => {
      fireEvent.click(configure);
      await screen.findByRole("region", { name: "Conversation configuration" });
      expect(modalOcclusionActive()).toBe(true);
    };
    const expectConfigurationClosed = async () => {
      await waitFor(() => expect(screen.queryByRole("region", {
        name: "Conversation configuration",
      })).toBeNull());
      expect(useClientStore.getState().workspaceSelection).toEqual({ kind: "task" });
      expect(modalOcclusionActive()).toBe(false);
    };

    await openConfiguration();
    const conversation = screen.getByRole("treeitem", {
      name: /Tighten the launch prompt/,
    });
    fireEvent.click(conversation);
    await expectConfigurationClosed();
    const bucket = scratchBucketId("module-1");
    expect(conversation).toHaveAttribute("aria-selected", "true");
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-2");
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("terminal");

    await openConfiguration();
    fireEvent.click(screen.getByRole("treeitem", { name: /Navigation target/ }));
    await expectConfigurationClosed();
    expect(useClientStore.getState().selectedTaskId).toBe("story-1");

    seedModuleLinks([
      { id: "link-1", moduleId: "module-1", path: "/repos/ticketry" },
      { id: "link-2", moduleId: "module-2", path: "/repos/other" },
    ]);
    seedModuleOpenFixture("module-2", []);
    await openConfiguration();
    await act(async () => useClientStore.getState().selectModule("module-2"));
    await expectConfigurationClosed();
    expect(useClientStore.getState().selectedModuleId).toBe("module-2");

    await act(async () => useClientStore.getState().selectModule("module-1"));
    await openConfiguration();
    await act(async () => useStudioStore.getState().selectProject("project-2"));
    await expectConfigurationClosed();
    expect(useStudioStore.getState().selectedProjectId).toBe("project-2");
    expect(useClientStore.getState().selectedModuleId).toBeNull();
    expect(useClientStore.getState().selectedTaskId).toBeNull();
  });

  it("[overhaul-367] explains a zero-provider conversation refusal without opening a tab", async () => {
    const operations: string[] = [];
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operation = documentOperationName(document);
      operations.push(operation);
      if (operation === "CreateTerminalSession") {
        throw new FoundationGraphQlError(
          "terminal_launch_invalid",
          "no_activated_providers: No activated providers are configured.",
        );
      }
      if (operation === "InstantRunTickets") return { tickets: [] } as never;
      if (operation === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      if (operation === "LoadModuleLinks") {
        return {
          moduleLinks: { __typename: "ModuleLinksConnection", nodes: [{
            __typename: "ModuleLinks",
            id: "link-1",
            moduleId: "module-1",
            path: "/repos/ticketry",
          }] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    seedModuleLinks([
      { id: "link-1", moduleId: "module-1", path: "/repos/ticketry" },
    ]);
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    render(
      <StudioApolloProvider>
        <TasksPane />
        <ModalHost />
      </StudioApolloProvider>,
    );

    fireEvent.click(await screen.findByRole("treeitem", {
      name: /New conversation/,
    }));
    expect(await screen.findByText(
      "To run agent work, activate a provider in Settings > Model configuration. "
        + "You can keep planning without one.",
    )).toBeVisible();
    expect(operations.filter((operation) => operation === "CreateTerminalSession"))
      .toHaveLength(1);
    expect(useTerminalStore.getState().sessions).toEqual({});
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
    expect(screen.queryByRole("treeitem", { name: /Untitled instant chat/ }))
      .toBeNull();
  });

  it("creates and selects a conversation when Enter activates New conversation", async () => {
    const tickets: Array<{
      __typename: "InstantRunTicket";
      user_title: string | null;
      agent_run_id: string;
      title: string;
      started_at: string;
      host: string;
      t3_thread_id: string | null;
      ended_at: string | null;
      end_kind: string | null;
      outside_activity_at: string | null;
      closed_at: string | null;
      closed_by: string | null;
    }> = [];
    const operations: Array<{ operationName: string; variables: unknown }> = [];
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      operations.push({ operationName, variables });
      if (operationName === "InstantRunTickets") {
        return { tickets: [...tickets] } as never;
      }
      if (operationName === "CreateTerminalSession") {
        tickets.push({
          __typename: "InstantRunTicket",
          user_title: null,
          agent_run_id: "instant-run-new",
          title: "Untitled instant chat",
          started_at: "2026-08-30T12:00:00Z",
          host: "terminal",
          t3_thread_id: null,
          ended_at: null,
          end_kind: null,
          outside_activity_at: null,
          closed_at: null,
          closed_by: null,
        });
        return {
          terminal_session: {
            __typename: "AgentTerminalSessions",
            agent_run_id: "instant-run-new",
            module_id: "module-1",
            scope: "instant",
            doc_rel_path: null,
            created_at: "2026-08-30T12:00:00Z",
            agent_run: {
              __typename: "AgentRuns",
              id: "instant-run-new",
              agent: "codex",
              launch_state: null,
              launch_model: "gpt-5.6",
            },
          },
        } as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      if (operationName === "LoadModuleLinks") {
        return {
          moduleLinks: {
            __typename: "ModuleLinksConnection",
            nodes: [{
              __typename: "ModuleLinks",
              id: "link-1",
              moduleId: "module-1",
              path: "/repos/ticketry",
            }],
          },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    seedModuleLinks([
      { id: "link-1", moduleId: "module-1", path: "/repos/ticketry" },
    ]);
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {},
      automationAttempts: {},
      automationByTask: {},
    });
    useClientStore.setState({
      selectedTaskId: TEMP_TASK_ID,
      sidebarVisible: false,
      editViewZone: "stories",
      workspaces: {},
      activeByTask: {},
    });

    render(
      <StudioApolloProvider>
        <ConversationKeymapHarness />
        <TasksPane />
        <ModalHost />
      </StudioApolloProvider>,
    );

    const newConversation = await screen.findByRole("treeitem", {
      name: /New conversation/,
    });
    expect(newConversation).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(window, { key: "Enter" });
    const created = await screen.findByRole("treeitem", {
      name: /Untitled instant chat/,
    });
    await waitFor(() => expect(created).toHaveAttribute("aria-selected", "true"));
    expect(screen.queryByPlaceholderText(/Type a prompt/)).toBeNull();
    expect(screen.queryByText("Select Agent")).toBeNull();
    const create = operations.find(
      (operation) => operation.operationName === "CreateTerminalSession",
    );
    expect(create?.variables).toMatchObject({
      kind: "instant",
    });
    expect(create?.variables).not.toHaveProperty("prompt");
    expect(create?.variables).not.toHaveProperty("provider");
    expect(create?.variables).not.toHaveProperty("model");
    expect(create?.variables).not.toHaveProperty("reasoning");
  });

  it("shows only the terminal owned by the selected conversation row", async () => {
    const bucket = scratchBucketId("module-1");
    useClientStore.setState({
      selectedTaskId: TEMP_TASK_ID,
      workspaces: {
        [bucket]: { active: "terminal", activeDocId: null, closedDocIds: [] },
      },
      activeByTask: { [bucket]: "session-2" },
    });

    render(
      <StudioApolloProvider>
        <SelectedTicketContent
          bucket={bucket}
          projectId="project-1"
          moduleId="module-1"
          owner="studio"
          details={<div>Conversation details</div>}
          conversationRunId="instant-run-2"
        />
      </StudioApolloProvider>,
    );

    await waitFor(() => expect(screen.getAllByRole("tab")).toHaveLength(1));
    expect(screen.queryByRole("tab", { name: "Details" })).toBeNull();
    expect(screen.queryByRole("button", { name: "＋ Agent" })).toBeNull();
    expect(screen.getByRole("tab")).toHaveAccessibleName(/codex/i);
  });

  it("focuses the clicked conversation on the first click, not the remembered one", async () => {
    const bucket = scratchBucketId("module-1");
    localStorage.setItem(
      "studio.activeWorkspaceByBucket:v2",
      JSON.stringify({
        [bucket]: { kind: "terminal", agentRunId: "instant-run-1" },
      }),
    );
    useClientStore.setState({
      selectedTaskId: null,
      workspaces: {},
      activeByTask: {},
    });

    render(
      <StudioApolloProvider>
        <TasksPane />
        <ConversationWorkspaceHarness />
      </StudioApolloProvider>,
    );

    const row = await screen.findByRole("treeitem", {
      name: /Tighten the launch prompt/,
    });
    fireEvent.click(row);

    await waitFor(() =>
      expect(useClientStore.getState().workspaces[bucket]?.active).toBe("terminal"),
    );
    expect(useClientStore.getState().activeByTask[bucket]).toBe("session-2");
    expect(row).toHaveAttribute("aria-selected", "true");
  });

  it("[overhaul-259] keeps safe conversation titles unless Codex returns an accepted name", async () => {
    const operations: Array<{ operationName: string; variables: unknown }> = [];
    let titleReads = 0;
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      operations.push({ operationName, variables });
      if (operationName === "InstantRunTickets") {
        return {
          tickets: [{
            __typename: "InstantRunTicket",
            user_title: null,
            agent_run_id: "instant-run-2",
            title: "Safe launch title",
            started_at: "2026-08-30T11:00:00Z",
            host: "terminal",
            t3_thread_id: null,
            ended_at: null,
            end_kind: null,
            outside_activity_at: null,
            closed_at: null,
            closed_by: null,
          }],
        } as never;
      }
      if (operationName === "InstantRunTicketTitle") {
        titleReads += 1;
        if (titleReads === 3) throw new Error("app-server unavailable");
        return {
          // Delivery fixture only; the real Codex smoke test verifies naming.
          title: titleReads === 1 ? null : titleReads === 4 ? "   " : "Terminal Issue Investigation",
        } as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {
        "instant-run-2": {
          agent_run_id: "instant-run-2",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "claude",
          scope: "instant",
          state: "working",
          provider_session_id: "claude-thread-2",
          started_at: "2026-08-30T11:00:00Z",
          updated_at: "2026-08-30T11:00:00Z",
        },
      },
      automationAttempts: {},
      automationByTask: {},
    });

    const view = render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    fireEvent.click(await screen.findByRole("treeitem", {
      name: /Safe launch title/,
    }));

    await waitFor(() => expect(screen.getByRole("treeitem", {
      name: /Safe launch title/,
    })).toHaveAttribute("aria-selected", "true"));
    expect(operations.filter(
      ({ operationName }) => operationName === "InstantRunTicketTitle",
    )).toEqual([]);

    act(() => {
      const status = useAgentStatusStore.getState();
      status.upsertRun({
        ...status.runs["instant-run-2"],
        agent: "codex",
        provider_session_id: "codex-thread-2",
        updated_at: "2026-08-30T11:00:01Z",
      });
    });

    const sessions = structuredClone(useTerminalStore.getState().sessions);
    const sessionByRun = structuredClone(useTerminalStore.getState().sessionByRun);
    const runs = structuredClone(useAgentStatusStore.getState().runs);
    await waitFor(() => expect(operations.filter(
      ({ operationName }) => operationName === "InstantRunTicketTitle",
    )).toHaveLength(1));
    expect(screen.getAllByText("Safe launch title")).toHaveLength(3);

    act(() => {
      useClientStore.getState().setActive(scratchBucketId("module-1"), "details");
    });
    fireEvent.click(screen.getByRole("treeitem", { name: /Safe launch title/ }));

    await waitFor(() => {
      expect(operations.filter(
        ({ operationName }) => operationName === "InstantRunTicketTitle",
      )).toEqual([
        {
          operationName: "InstantRunTicketTitle",
          variables: { agentRunId: "instant-run-2" },
        },
        {
          operationName: "InstantRunTicketTitle",
          variables: { agentRunId: "instant-run-2" },
        },
      ]);
      expect(screen.getAllByText("Terminal Issue Investigation")).toHaveLength(3);
    });
    expect(screen.getByTestId("details-or-terminal-pane-title")).toHaveAttribute(
      "data-title-casing",
      "preserve",
    );
    expect(JSON.stringify(localStorage)).not.toContain("Terminal Issue Investigation");

    await act(refreshTerminalHoldings);
    expect(screen.getAllByText("Terminal Issue Investigation")).toHaveLength(3);

    view.unmount();
    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    await waitFor(() => expect(operations.filter(
      ({ operationName }) => operationName === "InstantRunTicketTitle",
    )).toHaveLength(3));
    expect(screen.getAllByText("Terminal Issue Investigation")).toHaveLength(3);

    // A blank read after the unavailable service cannot erase the accepted name.
    act(() => useClientStore.getState().setActive(scratchBucketId("module-1"), "details"));
    fireEvent.click(screen.getByRole("treeitem", { name: /Terminal Issue Investigation/ }));
    await waitFor(() => expect(operations.filter(
      ({ operationName }) => operationName === "InstantRunTicketTitle",
    )).toHaveLength(4));
    expect(screen.getAllByText("Terminal Issue Investigation")).toHaveLength(3);
    expect(useTerminalStore.getState().sessions).toEqual(sessions);
    expect(useTerminalStore.getState().sessionByRun).toEqual(sessionByRun);
    expect(useAgentStatusStore.getState().runs).toEqual(runs);
    expect(operations.some(({ operationName }) => operationName === "UpdateInstantConversationTitle")).toBe(false);
  });

  it("[overhaul-261] refreshes the settled Codex conversation on return and startup", async () => {
    const titleReads: string[] = [];
    let codexTitle = "Initial Codex name";
    let resolveRename!: () => void;
    const renamedResponse = new Promise<void>((resolve) => {
      resolveRename = resolve;
    });
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      if (operationName === "InstantRunTickets") {
        return {
          tickets: [
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-2",
              title: "Safe launch title",
              started_at: "2026-08-30T11:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
            {
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-1",
              title: "Other conversation",
              started_at: "2026-08-30T10:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            },
          ],
        } as never;
      }
      if (operationName === "InstantRunTicketTitle") {
        titleReads.push((variables as { agentRunId: string }).agentRunId);
        if (titleReads.length === 2) await renamedResponse;
        return { title: codexTitle } as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    const view = render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );
    const selected = await screen.findByRole("treeitem", {
      name: /Safe launch title/,
    });
    const other = screen.getByRole("treeitem", { name: /Other conversation/ });
    act(() => useAgentStatusStore.setState({
      projectId: "project-1",
      runs: Object.fromEntries(["1", "2"].map((suffix) => [
        `instant-run-${suffix}`,
        {
          agent_run_id: `instant-run-${suffix}`,
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "instant",
          state: "working",
          provider_session_id: `codex-thread-${suffix}`,
          started_at: `2026-08-30T1${suffix}:00:00Z`,
          updated_at: `2026-08-30T1${suffix}:00:00Z`,
        },
      ])),
      automationAttempts: {},
      automationByTask: {},
    }));

    fireEvent.click(selected);
    expect(titleReads).toEqual([]);
    await waitFor(() => expect(titleReads).toEqual(["instant-run-2"]));
    expect(screen.getAllByText("Initial Codex name")).toHaveLength(3);

    codexTitle = "Renamed in Codex";
    fireEvent.click(other);
    fireEvent.click(selected);
    fireEvent.click(other);
    fireEvent.click(selected);
    expect(titleReads).toEqual(["instant-run-2"]);
    await waitFor(() => expect(titleReads).toEqual([
      "instant-run-2",
      "instant-run-2",
    ]));
    fireEvent.click(other);
    fireEvent.click(selected);
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(titleReads).toHaveLength(2);
    await act(async () => resolveRename());
    await waitFor(() => {
      expect(screen.getAllByText("Renamed in Codex")).toHaveLength(3);
    });
    await waitFor(() => expect(titleReads).toEqual([
      "instant-run-2", "instant-run-2", "instant-run-2",
    ]));

    document.dispatchEvent(new Event("visibilitychange"));
    screen.getByTestId("selected-conversation-terminal").focus();
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(titleReads).toEqual(["instant-run-2", "instant-run-2", "instant-run-2"]);

    view.unmount();
    useClientStore.setState({
      selectedTaskId: TEMP_TASK_ID,
      workspaces: {},
      activeByTask: {},
    });
    expect(localStorage.getItem("studio.activeWorkspaceByBucket:v2"))
      .toContain("instant-run-2");

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );
    await waitFor(() => expect(titleReads).toEqual([
      "instant-run-2",
      "instant-run-2",
      "instant-run-2",
      "instant-run-2",
    ]));
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(titleReads).toHaveLength(4);
  });

  it.each([
    { caseName: "[CODING-1512] rereads the selected conversation's title when its run changes lifecycle state", pendingInitialRead: false },
    { caseName: "[overhaul-598] displays the first terminal request name when its lifecycle refresh overlaps an earlier neutral read", pendingInitialRead: true },
  ])("$caseName", async ({ pendingInitialRead }) => {
    const titleReads: string[] = [];
    let codexTitle: string | null = null;
    let releaseInitialRead!: () => void;
    const initialReadGate = new Promise<void>((resolve) => { releaseInitialRead = resolve; });
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      if (operationName === "InstantRunTickets") {
        return {
          tickets: [{
            __typename: "InstantRunTicket",
            user_title: null,
            agent_run_id: "instant-run-2",
            title: "Safe launch title",
            started_at: "2026-08-30T11:00:00Z",
            host: "terminal",
            t3_thread_id: null,
            ended_at: null,
            end_kind: null,
            outside_activity_at: null,
            closed_at: null,
            closed_by: null,
          }],
        } as never;
      }
      if (operationName === "InstantRunTicketTitle") {
        titleReads.push((variables as { agentRunId: string }).agentRunId);
        const response = { title: codexTitle };
        if (pendingInitialRead && titleReads.length === 1) await initialReadGate;
        return response as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    const run = (state: "working" | "turn_complete" | "needs_input") => ({
      agent_run_id: "instant-run-2",
      project_id: "project-1",
      task_id: null,
      module_id: "module-1",
      agent: "codex",
      scope: "instant" as const,
      state,
      provider_session_id: "codex-thread-2",
      started_at: "2026-08-30T11:00:00Z",
      updated_at: `2026-08-30T11:0${state.length % 10}:00Z`,
    });
    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );
    const selected = await screen.findByRole("treeitem", {
      name: /Safe launch title/,
    });
    act(() => useAgentStatusStore.setState({
      projectId: "project-1",
      runs: { "instant-run-2": run("working") },
      automationAttempts: {},
      automationByTask: {},
    }));
    const sessions = structuredClone(useTerminalStore.getState().sessions);
    const sessionByRun = structuredClone(useTerminalStore.getState().sessionByRun);
    fireEvent.click(selected);
    await waitFor(() => expect(titleReads).toEqual(["instant-run-2"]));
    expect(screen.getAllByText("Safe launch title").length).toBeGreaterThan(0);

    // A first substantive request arrives in the existing terminal, and Codex
    // names its thread before the turn settles. The earlier blank read may
    // still be pending; this lifecycle refresh must read the new provider name.
    codexTitle = "Terminal Issue Investigation";
    act(() => useAgentStatusStore.setState({
      runs: { "instant-run-2": run("turn_complete") },
    }));
    if (pendingInitialRead) {
      // Let the debounced lifecycle refresh meet the still-pending read.
      await act(async () => { await new Promise((resolve) => setTimeout(resolve, 150)); });
      expect(screen.getAllByText("Safe launch title").length).toBeGreaterThan(0);
      await act(async () => { releaseInitialRead(); });
    }
    await waitFor(() => {
      expect(selected).toHaveTextContent("Terminal Issue Investigation");
      expect(screen.getByTestId("details-or-terminal-pane-title"))
        .toHaveTextContent("Terminal Issue Investigation");
    });
    expect(titleReads).toEqual(["instant-run-2", "instant-run-2"]);

    // A later lifecycle refresh retains the first request's provider name.
    codexTitle = "Terminal Issue Investigation";
    act(() => useAgentStatusStore.setState({
      runs: { "instant-run-2": run("needs_input") },
    }));
    await waitFor(() => {
      expect(titleReads).toHaveLength(3);
      expect(screen.getAllByText("Terminal Issue Investigation").length)
        .toBeGreaterThan(0);
    });
    expect(titleReads).toHaveLength(3);
    expect(useAgentStatusStore.getState().runs["instant-run-2"].provider_session_id)
      .toBe("codex-thread-2");
    expect(useTerminalStore.getState().sessions).toEqual(sessions);
    expect(useTerminalStore.getState().sessionByRun).toEqual(sessionByRun);
  });

  it("waits for the selected conversation's Apollo cache row before reading its title", async () => {
    const operations: string[] = [];
    let resolveTickets!: (value: unknown) => void;
    const ticketsResponse = new Promise((resolve) => {
      resolveTickets = resolve;
    });
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      operations.push(operationName);
      if (operationName === "InstantRunTickets") {
        return (await ticketsResponse) as never;
      }
      if (operationName === "InstantRunTicketTitle") {
        return { title: "Cached only after the row exists" } as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        return {
          module: { __typename: "WorktrackerIssueConnection", nodes: [] },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalExecutor(document, variables);
    });
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {
        "instant-run-2": {
          agent_run_id: "instant-run-2",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "instant",
          state: "working",
          provider_session_id: "codex-thread-2",
          started_at: "2026-08-30T11:00:00Z",
          updated_at: "2026-08-30T11:00:01Z",
        },
      },
      automationAttempts: {},
      automationByTask: {},
    });
    const bucket = scratchBucketId("module-1");
    useClientStore.setState({
      selectedTaskId: TEMP_TASK_ID,
      workspaces: {
        [bucket]: { active: "terminal", activeDocId: null, closedDocIds: [] },
      },
      activeByTask: { [bucket]: "session-2" },
    });

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    await waitFor(() => expect(operations).toContain("InstantRunTickets"));
    expect(operations).not.toContain("InstantRunTicketTitle");

    await act(async () => resolveTickets({
      tickets: [{
        __typename: "InstantRunTicket",
        user_title: null,
        agent_run_id: "instant-run-2",
        title: "Safe launch title",
        started_at: "2026-08-30T11:00:00Z",
        host: "terminal",
        t3_thread_id: null,
        ended_at: null,
        end_kind: null,
        outside_activity_at: null,
        closed_at: null,
        closed_by: null,
      }],
    }));

    await waitFor(() => {
      expect(operations.filter(
        (operationName) => operationName === "InstantRunTicketTitle",
      )).toHaveLength(1);
      expect(screen.getAllByText("Cached only after the row exists")).toHaveLength(3);
    });
  });

  it("[overhaul-282] titles a selected instant conversation whose run already left the live holding", async () => {
    const titleReads: string[] = [];
    installDesktopGraphQlRuntime(async (document, variables) => {
      const operationName = documentOperationName(document);
      if (operationName === "InstantRunTickets") {
        return {
          tickets: [{
            __typename: "InstantRunTicket",
            user_title: null,
            agent_run_id: "instant-run-2",
            title: "Safe launch title",
            started_at: "2026-08-30T11:00:00Z",
            host: "terminal",
            t3_thread_id: null,
            ended_at: null,
            end_kind: null,
            outside_activity_at: null,
            closed_at: null,
            closed_by: null,
          }],
        } as never;
      }
      if (operationName === "InstantRunTicketTitle") {
        titleReads.push((variables as { agentRunId: string }).agentRunId);
        return { title: "Ended Codex thread name" } as never;
      }
      if (operationName === "WorkTrackerModuleOpen") {
        // The module read and the ended-runs read address the same
        // `worktrackerIssue` root field, so the module has to come back the way
        // the host returns it or the ended runs are read off an empty list.
        return {
          module: {
            __typename: "WorktrackerIssueConnection",
            nodes: [{
              __typename: "WorktrackerIssue",
              id: "module-1",
              name: "Ticketry",
              project_id: "project-1",
              sequence_id: 1,
              is_archived: false,
              issue_type: "module-type",
              rank: "0",
              project: {
                __typename: "WorktrackerProject",
                id: "project-1",
                slug: "ticketry",
              },
            }],
          },
          work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
        } as never;
      }
      return terminalSessionReadExecutor({
        ...emptyTerminalReads,
        readModuleScratchEndedRuns: async () => [{
          agent_run_id: "instant-run-2",
          agent: "codex",
          scope: "instant",
          provider_session_id: "codex-thread-2",
          started_at: "2026-08-30T11:00:00Z",
          ended_at: "2026-08-30T11:30:00Z",
          terminated_at: null,
        }],
      })(document, variables);
    });
    // The live-only snapshot no longer holds the ended run (overhaul-278).
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {},
      automationAttempts: {},
      automationByTask: {},
    });

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );

    fireEvent.click(await screen.findByRole("treeitem", {
      name: /Safe launch title/,
    }));

    await waitFor(() => expect(titleReads).toEqual(["instant-run-2"]));
    await waitFor(() => expect(
      screen.getByTestId("details-or-terminal-pane-title"),
    ).toHaveTextContent("Ended Codex thread name"));
  });

  it.each([
    { caseName: "[overhaul-264] refreshes the selected Codex conversation after its title reader restarts", pendingUnavailableRead: false },
    { caseName: "[overhaul-599] retains the safe conversation through a pending failed read and accepts its first-request title after resident recovery", pendingUnavailableRead: true },
  ])("$caseName", async ({ pendingUnavailableRead }) => {
    let titleReads = 0;
    let releaseUnavailableRead!: () => void;
    const unavailableReadGate = new Promise<void>((resolve) => { releaseUnavailableRead = resolve; });
    let publishRestart: (() => void) | undefined;
    const terminalExecutor = terminalSessionReadExecutor(emptyTerminalReads);
    installDesktopGraphQlRuntime(
      async (document, variables) => {
        const operationName = documentOperationName(document);
        if (operationName === "InstantRunTickets") {
          return {
            tickets: [{
              __typename: "InstantRunTicket",
              user_title: null,
              agent_run_id: "instant-run-2",
              title: "Safe launch title",
              started_at: "2026-08-30T11:00:00Z",
              host: "terminal",
              t3_thread_id: null,
              ended_at: null,
              end_kind: null,
              outside_activity_at: null,
              closed_at: null,
              closed_by: null,
            }],
          } as never;
        }
        if (operationName === "InstantRunTicketTitle") {
          titleReads += 1;
          if (pendingUnavailableRead && titleReads === 1) {
            await unavailableReadGate;
            throw new Error("resident title service unavailable");
          }
          return {
            title: titleReads === 1 ? null : "Terminal Issue Investigation",
          } as never;
        }
        if (operationName === "WorkTrackerModuleOpen") {
          return {
            module: { __typename: "WorktrackerIssueConnection", nodes: [] },
            work_items: { __typename: "WorktrackerIssueConnection", nodes: [] },
          } as never;
        }
        return terminalExecutor(document, variables);
      },
      (operation, next) => {
        if (operation.operationName !== "InstantRunTicketTitleRestarted") return;
        publishRestart = () => next({ instant_run_ticket_title_restarted: true });
      },
    );
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {
        "instant-run-2": {
          agent_run_id: "instant-run-2",
          project_id: "project-1",
          task_id: null,
          module_id: "module-1",
          agent: "codex",
          scope: "instant",
          state: "working",
          provider_session_id: "codex-thread-2",
          started_at: "2026-08-30T11:00:00Z",
          updated_at: "2026-08-30T11:00:01Z",
        },
      },
      automationAttempts: {},
      automationByTask: {},
    });

    render(
      <StudioApolloProvider>
        <TasksPane />
        <SelectedTicket />
      </StudioApolloProvider>,
    );
    fireEvent.click(await screen.findByRole("treeitem", {
      name: /Safe launch title/,
    }));

    await waitFor(() => {
      expect(titleReads).toBe(1);
      expect(publishRestart).toBeTypeOf("function");
    });
    expect(screen.getAllByText("Safe launch title")).toHaveLength(3);

    act(() => publishRestart?.());
    await new Promise((resolve) => setTimeout(resolve, 25));
    act(() => publishRestart?.());
    await new Promise((resolve) => setTimeout(resolve, 25));
    act(() => publishRestart?.());

    expect(titleReads).toBe(1);
    if (pendingUnavailableRead) {
      await act(async () => { await new Promise((resolve) => setTimeout(resolve, 150)); });
      expect(screen.getAllByText("Safe launch title")).toHaveLength(3);
      expect(screen.getByTestId("selected-conversation-terminal")).toBeVisible();
      await act(async () => { releaseUnavailableRead(); });
    }

    await waitFor(() => {
      expect(screen.getAllByText("Terminal Issue Investigation")).toHaveLength(3);
    });
    expect(titleReads).toBe(2);
  });
});
