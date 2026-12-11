import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { statusStreamFeed } from "../features/agents/status/stream/statusStreamFeed";
import { WorktreeSwitcher } from "../features/agents/worktrees/changes/WorktreeSwitcher";
import { WorktreeBlock } from "../features/agents/worktrees";
import { createDesktopRuntime } from "../runtime/desktopRuntime";
import { initializeStudioRuntime } from "../runtime";
import { replaceAgentStatusSnapshot, switchAgentStatusProject } from "../features/agents/status/apolloHolding";

const edition = vi.hoisted(() => ({ core: true }));
vi.mock("../shared/config/edition", () => ({ editionHas: () => edition.core }));
const taskId = "60000000-0000-0000-0000-000000000850";
const status = {
  __typename: "WorktreeStatusView", kind: "worktree", task_id: taskId,
  top_level_task_id: taskId, is_shared: false, branch: "run/CODING-850-child",
  base_branch: "parent-run", base_commit: "0123456789abcdef", path: "/runs/child",
  state: "active", clean: true, dirty: false, ahead: 2, behind: 1,
  conflict: false, checkout_present: true, adopted_from_t3: false, ephemeral: true, reason: null,
};
async function mount(overrides = {}, heldReason: string | null = null, live: boolean | string = false, pipelineStatus = "held", stepKind = "merge", showSwitcher = false) {
  const requests: string[] = [];
  const checkout = { ...status, ...overrides };
  const pipeline = { reason: heldReason, status: pipelineStatus };
  initializeStudioRuntime(await createDesktopRuntime({
    invoke: vi.fn().mockResolvedValue({ status: "already_trusted", approval: null, serviceHealth: { state: "ready", service: "backend", message: null, logPointer: null }, initialNotices: [] }),
    createGraphQlProxy: () => ({ graphql_execute: async (json: string) => {
      const { operationName } = JSON.parse(json);
      requests.push(operationName);
      if (operationName === "WorktreeStatus") return JSON.stringify({ data: { worktree_status: { ...checkout } } });
      if (operationName === "CurrentWorktrees") return JSON.stringify({ data: { worktrees: { __typename: "WorktreesConnection", nodes: [
        { __typename: "Worktrees", id: "retained-run", taskId, branch: checkout.branch, ephemeral: true, status: checkout.state,
          issue: { __typename: "WorktrackerIssue", id: taskId, name: "Parallel child", sequenceId: 850 },
          project: { __typename: "WorktrackerProject", id: "recovery-project", slug: "CODING" } },
      ] } } });
      if (operationName === "ModuleVersionControl") return JSON.stringify({ data: { module_version_control: {
        __typename: "ModuleVersionControlView", module_id: "module", worktrees_truncated: false,
        checkout: { __typename: "ModuleCheckoutChangesView", available: true, reason: null,
          branch: "main", default_branch: "main", committed_count: 0, pull_request_creation_eligible: false,
          baseline: "main", baseline_kind: "upstream", clean: true, dirty: false, unpushed_count: 0,
          truncated: false, files: [], insertions: 0, deletions: 0 },
        worktrees: [{ __typename: "CurrentWorktreeView", kind: "task", task_id: taskId,
          task_key: "CODING-850", task_name: "Parallel child", branch: checkout.branch,
          available: true, clean: checkout.clean, dirty: checkout.dirty,
          unpushed_count: checkout.ahead, pull_request_state: "none", reason: checkout.reason }],
      } } });
      if (operationName === "WorktreeRunRecovery") return JSON.stringify({ data: { stagePipelineRuns: { __typename: "StagePipelineRunsConnection", nodes: pipeline.reason ? [{ __typename: "StagePipelineRuns", id: "held", status: pipeline.status, heldReason: pipeline.reason, currentStepIndex: 0, pipelineSnapshot: JSON.stringify({ steps: [{ kind: stepKind }] }) }] : [] } } });
      if (operationName === "WorktreeDiscard") return JSON.stringify({ data: { worktree_discard: { removed: true, reason: "", status: { ...status, kind: "none", ephemeral: false } } } });
      throw new Error(`Unexpected ${operationName}`);
    }, graphql_subscribe: vi.fn() }) as never,
  }));
  if (live) {
    switchAgentStatusProject("project");
    replaceAgentStatusSnapshot("project", [{ agent_run_id: "live", task_id: typeof live === "string" ? live : taskId.replace(/-/g, ""), module_id: "module", scope: "task", state: "working", updated_at: "2026-10-13T00:00:00Z" }], []);
  }
  const changes = vi.fn();
  render(<>
    <WorktreeBlock taskId={taskId} onViewChanges={changes} />
    {showSwitcher && <WorktreeSwitcher moduleId="module" selectedTaskId={taskId} onOpenModule={() => undefined} onOpenTask={changes} />}
  </>);
  await screen.findByRole("button", { name: "Show worktree details" });
  fireEvent.click(screen.getByRole("button", { name: "Show worktree details" }));
  return { requests, changes, pipeline, checkout };
}
beforeEach(() => { edition.core = true; statusStreamFeed.resetCursors("recovery-project"); });
afterEach(() => { statusStreamFeed.stop(); });
describe("run worktree Details acceptance", () => {
  it("[overhaul-896] identifies the owned run checkout and recorded base", async () => {
    await mount();
    expect(screen.getByText("Parallel run worktree")).toBeTruthy();
    expect(screen.getByText("base parent-run@0123456")).toBeTruthy();
    expect(screen.getByText("Clean")).toBeTruthy();
    expect(screen.getByText("↑2 ↓1 vs parent-run")).toBeTruthy();
    expect(screen.getByText("Removed after its Merge step integrates")).toBeTruthy();
    expect(screen.queryByText("Completion keeps the worktree")).toBeNull();
  });
  it.each([null, "Work after integration", "Integration evidence unavailable"])(
    "[overhaul-897] retains integrated checkouts with authoritative retention copy: %s", async (reason) => {
      await mount({ state: "integrated", reason });
      expect(screen.getByText(reason ?? "Integrated · cleanup pending")).toBeTruthy();
      if (reason) expect(screen.queryByText("Integrated · cleanup pending")).toBeNull();
    });
  it.each([taskId, taskId.replace(/-/g, "")])("[overhaul-898] disables discard while owner %s has a live run", async (liveTaskId) => {
    const { requests } = await mount({}, null, liveTaskId);
    expect(screen.getByRole("button", { name: "Discard" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(screen.queryByRole("button", { name: "Yes, discard" })).toBeNull();
    expect(requests).not.toContain("WorktreeDiscard");
  });
  it("[overhaul-899] shows held recovery with retained path and confirmed discard", async () => {
    const { requests, changes } = await mount({}, "Merge checks failed");
    expect(await screen.findByText("Merge checks failed")).toBeTruthy();
    expect(screen.getByText("/runs/child")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open Changes" }));
    expect(changes).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(requests).not.toContain("WorktreeDiscard");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(requests).not.toContain("WorktreeDiscard");
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    fireEvent.click(screen.getByRole("button", { name: "Yes, discard" }));
    await screen.findByRole("button", { name: "+ Worktree" });
    expect(requests.filter(name => name === "WorktreeDiscard")).toHaveLength(1);
  });
  it("[overhaul-900] preserves the manual worktree summary and discard control", async () => {
    await mount({ ephemeral: false });
    expect(screen.queryByText("Parallel run worktree")).toBeNull();
    expect(screen.getByText("Completion keeps the worktree")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Discard" })).toBeEnabled();
  });
  it("[overhaul-901] identifies work retained after integration", async () => {
    await mount({ state: "integrated", reason: "Work after integration" });
    expect(screen.getByText("Work after integration")).toBeTruthy();
    expect(screen.queryByText("Completion keeps the worktree")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(screen.getByRole("button", { name: "Yes, discard" })).toBeEnabled();
    await act(async () => {
      switchAgentStatusProject("project");
      replaceAgentStatusSnapshot("project", [{ agent_run_id: "arrived", task_id: taskId.replace(/-/g, ""), module_id: "module", scope: "task", state: "working", updated_at: "2026-10-13T00:00:00Z" }], []);
    });
    expect(screen.getByRole("button", { name: "Yes, discard" })).toBeDisabled();
  });
  it("does not display a historical hold when the latest pipeline has resumed", async () => {
    await mount({}, "Old Merge failure", false, "running");
    expect(screen.queryByText("Held at Merge")).toBeNull();
    expect(screen.queryByRole("button", { name: "Open Changes" })).toBeNull();
  });
  it("does not call a held shell step a Merge hold", async () => {
    await mount({}, "Shell failure", false, "held", "shell");
    expect(screen.queryByText("Held at Merge")).toBeNull();
    expect(screen.queryByText("Shell failure")).toBeNull();
  });
  it("shared descendants retain the shared control rather than run ownership controls", async () => {
    await mount({ is_shared: true, top_level_task_id: "owner" }, "Parent Merge failure");
    expect(screen.queryByText("Parallel run worktree")).toBeNull();
    expect(screen.getByText("Shared with its parent work item")).toBeTruthy();
    expect(screen.queryByText("Held at Merge")).toBeNull();
    expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();
  });
  it("[overhaul-921] refreshes already-open Details and Changes after Merge retains an integrated checkout", async () => {
    const { checkout, requests } = await mount({}, null, false, "running", "merge", true);
    fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
    const option = await screen.findByRole("option", { name: "Open CODING-850 Parallel child Changes" });
    const details = screen.getByTestId("worktree-details");
    expect(within(details).getByText("/runs/child")).toBeInTheDocument();
    expect(within(option).queryByText("Integrated · cleanup pending")).toBeNull();
    expect(within(details).queryByText("Integrated · cleanup pending")).toBeNull();

    let deliver: ((event: string) => void) | undefined;
    statusStreamFeed.start("recovery-project", { createProxy: () => ({
      graphql_execute: vi.fn(async () => "{}"),
      graphql_subscribe: async (_id: string, _request: string, onEvent: (event: string) => void) => {
        deliver = onEvent;
        return '{"type":"accepted"}';
      },
      graphql_unsubscribe: vi.fn(async () => true),
    }) as never });
    await waitFor(() => expect(deliver).toBeDefined());
    const send = (frame: unknown) => deliver?.(JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } }));
    await act(async () => {
      send({ __typename: "RunStatusSnapshot", project_id: "recovery-project", cursor: 1, at: "2026-10-13T00:00:00Z", runs: [], automation_attempts: [] });
      send({ __typename: "RunStatusCaughtUp", project_id: "recovery-project", cursor: 1 });
    });
    // Catch-up also refreshes these holdings. Let its active responses settle
    // before changing transport state so it cannot accidentally prove the event.
    await waitFor(() => {
      expect(requests.filter(name => name === "WorktreeStatus")).toHaveLength(2);
      expect(requests.filter(name => name === "CurrentWorktrees")).toHaveLength(2);
    });
    expect(within(details).queryByText("Integrated · cleanup pending")).toBeNull();
    expect(within(option).queryByText("Integrated · cleanup pending")).toBeNull();
    // The transport now reports an integrated checkout that still exists;
    // only the durable pipeline fact tells the mounted consumers to re-read it.
    checkout.state = "integrated";
    await act(async () => {
      send({
        __typename: "RunStatusEvent", cursor: 2, event_id: "merge-retained", project_id: "recovery-project",
        event_kind: "stage_pipeline_changed", payload_version: 1, subject_kind: "stage_pipeline_run", subject_id: "retained-pipeline",
        agent_run_id: null, automation_attempt_id: null, work_item_id: taskId.replace(/-/g, ""),
        payload: { pipelineRunId: "retained-pipeline", status: "running" }, committed_at: "2026-10-13T00:01:00Z",
      });
    });
    await waitFor(() => {
      expect(within(details).getByText("Integrated · cleanup pending")).toBeInTheDocument();
      expect(within(option).getByText("Integrated · cleanup pending")).toBeInTheDocument();
    }, { timeout: 4000 });
    expect(screen.getByTestId("worktree-details")).toBe(details);
    expect(screen.getByRole("option", { name: "Open CODING-850 Parallel child Changes" })).toBe(option);
    expect(within(details).getByText("/runs/child")).toBeInTheDocument();
    expect(requests).not.toContain("WorktreeDiscard");
  });
  it("[overhaul-905] refreshes held recovery and resume through durable pipeline events", async () => {
    const { pipeline } = await mount();
    let deliver: ((event: string) => void) | undefined;
    statusStreamFeed.start("recovery-project", { createProxy: () => ({
      graphql_execute: vi.fn(async () => "{}"),
      graphql_subscribe: async (_id: string, _request: string, onEvent: (event: string) => void) => {
        deliver = onEvent;
        return '{"type":"accepted"}';
      },
      graphql_unsubscribe: vi.fn(async () => true),
    }) as never });
    await waitFor(() => expect(deliver).toBeDefined());
    const send = (frame: unknown) => deliver?.(JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } }));
    await act(async () => {
      send({ __typename: "RunStatusSnapshot", project_id: "recovery-project", cursor: 1, at: "2026-10-13T00:00:00Z", runs: [], automation_attempts: [] });
      send({ __typename: "RunStatusCaughtUp", project_id: "recovery-project", cursor: 1 });
    });
    pipeline.reason = "Merge verification failed";
    const event = (cursor: number) => ({
      __typename: "RunStatusEvent", cursor, event_id: `pipeline-${cursor}`, project_id: "recovery-project",
      event_kind: "stage_pipeline_changed", payload_version: 1, subject_kind: "stage_pipeline_run", subject_id: "held",
      agent_run_id: null, automation_attempt_id: null, work_item_id: taskId.replace(/-/g, ""),
      payload: { pipelineRunId: "held", status: pipeline.status }, committed_at: "2026-10-13T00:01:00Z",
    });
    await act(async () => { send(event(2)); });
    expect(await screen.findByText("Merge verification failed")).toBeTruthy();
    pipeline.status = "running";
    await act(async () => { send(event(3)); });
    await waitFor(() => expect(screen.queryByText("Merge verification failed")).toBeNull());
  });
});
