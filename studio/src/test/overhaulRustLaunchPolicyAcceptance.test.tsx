import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AgentStartBox } from "../features/agent-start";
import { clearStartDraft } from "../features/agent-start/startDraft";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import { Terminal, useTerminalStore } from "../features/agents/terminal";
import { useClientStore } from "../state/clientStore";
import {
  installGraphQlViewerLeases,
  type RecordedGraphQlOperation,
} from "./desktopGraphQlRuntime";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import type { WorkItem } from "../shared/api/types";

const tauri = vi.hoisted(() => ({
  invoke: vi.fn(),
  desktopRuntime: true,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: tauri.invoke,
  isTauri: () => tauri.desktopRuntime,
}));

vi.mock("../features/agents/terminal/refresh", () => ({
  refreshTerminalHoldings: vi.fn().mockResolvedValue(undefined),
}));

function task(id = "task-1"): WorkItem {
  return {
    id,
    name: "Task",
    project_id: "project-1",
    sequence_id: 1,
    state: "state-1",
    description: "",
    parent_id: "module-1",
    sprint_id: null,
    sub_issues_count: 0,
    has_children: false,
    key: "TEST-1",
    is_archived: false,
    created_at: "2026-09-16T00:00:00Z",
    updated_at: "2026-09-16T00:00:00Z",
    rank: "a",
    issue_type: "story",
    blocked_by_ids: [],
    blocks_ids: [],
  };
}

describe("Rust launch-policy acceptance", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    tauri.desktopRuntime = true;
    tauri.invoke.mockResolvedValue({
      target_id: "task-1",
      agent: "codex",
      agent_run_id: "run-1",
    });
    useAgentStatusStore.setState({ projectId: "project-1", runs: {} });
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useClientStore.setState({ workspaces: {}, activeByTask: {} });
    clearStartDraft("task-1");
  });

  it("[overhaul-231] selects the started terminal early but waits to attach until launch returns", async () => {
    let acknowledge!: (value: unknown) => void;
    tauri.invoke.mockImplementation(() => new Promise((resolve) => {
      acknowledge = resolve;
    }));
    render(
      <AgentStartBox task={task()} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />,
    );

    const button = screen.getByRole("button", { name: "Run Implement" });
    fireEvent.click(button);
    await waitFor(() => expect(button).toHaveAttribute("aria-busy", "true"));

    act(() => {
      useAgentStatusStore.getState().upsertRun({
        agent_run_id: "run-early",
        project_id: "project-1",
        task_id: "task-1",
        module_id: "module-1",
        agent: "codex",
        scope: "task",
        state: "starting",
        effective_state: "starting",
        started_at: "2026-09-02T09:00:00Z",
        updated_at: "2026-09-02T09:00:00Z",
      });
    });

    await waitFor(() => {
      const sessionId = useTerminalStore.getState().sessionByRun["run-early"];
      expect(sessionId).toBeTruthy();
      expect(
        useTerminalStore.getState().sessions[sessionId!]
          ?.viewerAttachmentDeferred,
      ).toBe(true);
      expect(useClientStore.getState().activeByTask["task-1"]).toBe(sessionId);
      expect(useClientStore.getState().workspaces["task-1"]?.active)
        .toBe("terminal");
    });
    expect(button).toHaveAttribute("aria-busy", "true");

    acknowledge({ agent_run_id: "run-early" });
    // The box folds into one line that opens the agent it started.
    expect(await screen.findByText("Codex is starting")).toBeVisible();
    await waitFor(() => expect(button).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Open terminal" })).toBeVisible();
    expect(Object.values(useTerminalStore.getState().sessions)).toHaveLength(1);
    const sessionId = useTerminalStore.getState().sessionByRun["run-early"];
    expect(
      useTerminalStore.getState().sessions[sessionId]
        ?.viewerAttachmentDeferred,
    ).toBe(false);
  });

  it("does not mount a renderer for a launch whose runtime is still pending", () => {
    useTerminalStore.setState({
      sessions: {
        "pending-session": {
          sessionId: "pending-session",
          taskId: "task-1",
          projectId: "project-1",
          moduleId: "module-1",
          agent: "codex",
          status: "connecting",
          transport: "connecting",
          isPlanning: false,
          isInstant: false,
          initialPrompt: null,
          agentRunId: "run-pending",
          viewerAttachmentDeferred: true,
        },
      },
      sessionByRun: { "run-pending": "pending-session" },
    });

    render(<Terminal sessionId="pending-session" />);

    expect(screen.getByTestId("terminal-viewer-pending")).toBeInTheDocument();
    expect(tauri.invoke).not.toHaveBeenCalledWith(
      "viewer_attach",
      expect.anything(),
    );
  });

  it("[overhaul-81] routes the desktop launch action through Rust policy", async () => {
    const recorded = installGraphQlViewerLeases();
    render(
      <AgentStartBox task={task()} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Run Implement" }));

    await waitFor(() => {
      expect(tauri.invoke).toHaveBeenCalledWith(
        "desktop_launch_default_coding_agent",
        { issueId: "task-1" },
      );
    });
    expect(recorded).toHaveLength(0);
    await waitFor(() => {
      expect(
        useClientStore
          .getState()
          .toasts.some((toast) => toast.message === "Agent run started."),
      ).toBe(true);
    });
  });

  it("[overhaul-396] explains a desktop zero-provider refusal returned as a bare code", async () => {
    const recorded = installGraphQlViewerLeases();
    tauri.invoke.mockRejectedValue("no_activated_providers");
    render(
      <AgentStartBox task={task()} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Run Implement" }));

    await waitFor(() => {
      expect(useClientStore.getState().toasts).toContainEqual(
        expect.objectContaining({
          kind: "error",
          message:
            "Agent run could not be started: To run agent work, activate a provider in Settings > Model configuration. You can keep planning without one.",
        }),
      );
    });
    expect(tauri.invoke).toHaveBeenCalledWith(
      "desktop_launch_default_coding_agent",
      { issueId: "task-1" },
    );
    expect(recorded).toHaveLength(0);
    expect(useClientStore.getState().workspaces["task-1"]?.active)
      .not.toBe("terminal");
  });

  it("[overhaul-996] explains why a closed ticket cannot start an agent", async () => {
    tauri.invoke.mockRejectedValueOnce("ticket_closed");
    render(<AgentStartBox task={task()} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: "Run Implement" }));

    await waitFor(() => {
      expect(useClientStore.getState().toasts.at(-1)).toMatchObject({
        kind: "error",
        message: "Agent run could not be started: This ticket is closed. Move it to an open state to start an agent.",
      });
    });
    expect(useClientStore.getState().toasts.at(-1)?.actions ?? []).toEqual([]);
    expect(tauri.invoke).toHaveBeenCalledTimes(1);
    expect(useTerminalStore.getState().sessions).toEqual({});
  });

  it("launches a browser run over the GraphQL terminal seam without overriding launch authority", async () => {
    tauri.desktopRuntime = false;
    let createVariables: Record<string, unknown> | null = null;
    const recorded = installGraphQlViewerLeases(async (document, variables) => {
      if (documentOperationName(document) === "CreateTerminalSession") {
        createVariables = variables as Record<string, unknown>;
        return {
          terminal_session: {
            scope: "task",
            agent_run_id: "run-browser",
            module_id: "module-1",
            doc_rel_path: null,
            created_at: "2026-08-27T00:00:00Z",
            agent_run: null,
          },
        } as never;
      }
      return {} as never;
    });
    render(
      <AgentStartBox task={task("11111111-1111-4111-8111-111111111111")} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Run Implement" }));

    await waitFor(() => {
      expect(createVariables).not.toBeNull();
    });
    expect(tauri.invoke).not.toHaveBeenCalled();
    expect(createVariables).toMatchObject({
      projectId: "project-1",
      issueId: "11111111-1111-4111-8111-111111111111",
      moduleId: "module-1",
      targetId: "11111111-1111-4111-8111-111111111111",
      kind: "task",
      workingDirectoryIdentity: "task:11111111111141118111111111111111",
    });
    // A default interactive launch carries identities only: the backend's
    // launch authority resolves provider, model, reasoning, and prompt.
    for (const forbidden of [
      "provider",
      "model",
      "reasoning",
      "prompt",
      "policyReference",
    ]) {
      expect(createVariables).not.toHaveProperty(forbidden);
    }
    const launches = recorded.filter(
      (op: RecordedGraphQlOperation) =>
        op.operationName !== "CreateTerminalSession",
    );
    expect(launches).toHaveLength(0);
    await waitFor(() => {
      expect(
        useClientStore
          .getState()
          .toasts.some((toast) => toast.message === "Agent run started."),
      ).toBe(true);
    });
  });

  it("refuses to double-launch while a launch is in flight", async () => {
    tauri.desktopRuntime = true;
    let pending!: Promise<unknown>;
    tauri.invoke.mockImplementation(() => {
      pending = new Promise(() => {});
      return pending;
    });
    render(
      <AgentStartBox task={task()} moduleId="module-1" stageName="Implement" binding={{}} onOpenRun={vi.fn()} />,
    );

    const button = screen.getByRole("button", { name: "Run Implement" });
    fireEvent.click(button);
    await waitFor(() => expect(button).toHaveAttribute("aria-busy", "true"));
    fireEvent.click(button);

    await waitFor(() => {
      expect(tauri.invoke).toHaveBeenCalledTimes(1);
    });
  });

  it("authorizes that launch command in the main desktop window", async () => {
    const tauriRoot = resolve(process.cwd(), "src-tauri");
    const [build, capability] = await Promise.all([
      readFile(resolve(tauriRoot, "build.rs"), "utf8"),
      readFile(resolve(tauriRoot, "capabilities/studio-main.json"), "utf8"),
    ]);

    expect(build).toContain('"desktop_launch_default_coding_agent"');
    expect(JSON.parse(capability).permissions).toContain(
      "allow-desktop-launch-default-coding-agent",
    );
  });
});
