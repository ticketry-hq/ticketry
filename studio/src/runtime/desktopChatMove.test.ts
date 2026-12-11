import { expect, it, vi } from "vitest";
import { applyAgentRunState, replaceAgentStatusHolding } from "../features/agents/status/apolloHolding";
import type { RunRecord } from "../features/agents/status";
import { desktopChatMove } from "./desktopChatMove";
import { createDesktopRuntime, type DesktopRuntimeListen } from "./desktopRuntime";

const request = { operationId: "move-1", runId: "source", destinationMacId: "office" };
const ready = { macId: "office", name: "Office", here: false, availability: { kind: "ready" } };

it("hooks desktop Move to the native commands", async () => {
  const invoke = vi.fn().mockResolvedValue({
    serviceHealth: { state: "ready", service: null, message: null, logPointer: null },
  });
  expect((await createDesktopRuntime({ invoke })).chatMove).toBeDefined();
  expect(invoke.mock.calls).toEqual([["desktop_runtime_configuration"]]);
});

it("forwards the operation identity through a retry and reads the destination", async () => {
  const moved = { kind: "moved", destinationRunId: "continued", destinationMacId: "office" };
  const invoke = vi.fn().mockRejectedValueOnce(new Error("lost reply")).mockResolvedValue(moved);
  const runtime = desktopChatMove(invoke);
  await expect(runtime.move(request)).rejects.toThrow("lost reply");
  await expect(runtime.move(request)).resolves.toEqual(moved);
  expect(invoke.mock.calls).toEqual([
    ["desktop_move_board_chat", request],
    ["desktop_move_board_chat", request],
  ]);
});

it.each([true, false])("reads whether the original chat retired (%s)", async (sourceRetired) => {
  const moved = { kind: "moved", destinationRunId: "fresh", destinationMacId: "office", sourceRetired };
  await expect(desktopChatMove(vi.fn().mockResolvedValue(moved)).move(request)).resolves.toEqual(moved);
});

it("reads a refusal requiring a new operation", async () => {
  const refused = {
    kind: "refused", reason: "Fresh chat failed to start.", codeCopied: true, retrySameOperation: false,
  };
  await expect(desktopChatMove(vi.fn().mockResolvedValue(refused)).move(request)).resolves.toEqual(refused);
});

it.each([
  { kind: "moved" },
  { kind: "moved", destinationRunId: "fresh", destinationMacId: "other" },
  { kind: "moved", destinationRunId: "source", destinationMacId: "office" },
  { kind: "moved", destinationRunId: " " },
  { kind: "moved", destinationRunId: "fresh", destinationMacId: "office", sourceRetired: "false" },
  { kind: "conflict", sourceMacName: "Here" },
  { kind: "refused", reason: "Offline", codeCopied: "false" },
  { kind: "refused", reason: "Offline", retrySameOperation: "false" },
])("rejects an unreadable native response %j", async (answer) => {
  const invoke = vi.fn().mockResolvedValue(answer);
  await expect(desktopChatMove(invoke).move(request)).rejects.toThrow(/unreadable chat Move/);
});

it("refreshes readiness for a sibling run and Board membership and ignores a stale reply", async () => {
  const run = {
    agent_run_id: request.runId, task_id: "ticket", module_id: "module", scope: "task",
    agent: "codex", state: "working", updated_at: "2026-12-10T10:00:00Z", host: "t3_thread",
  } satisfies RunRecord;
  const sibling = { ...run, agent_run_id: "sibling" };
  const unrelated = { ...run, agent_run_id: "unrelated", task_id: "other-ticket" };
  replaceAgentStatusHolding({
    projectId: "project", complete: true, runs: { [request.runId]: run, sibling, unrelated },
    automationAttempts: {}, automationByTask: {}, stallEpoch: 0,
  });
  let finishInitial!: (data: unknown) => void;
  let membershipChanged!: () => void;
  const stop = vi.fn();
  const listen: DesktopRuntimeListen = async (_event, handler) => {
    membershipChanged = () => handler({ payload: null });
    return stop;
  };
  const invoke = vi.fn()
    .mockImplementationOnce(() => new Promise((resolve) => { finishInitial = resolve; }))
    .mockResolvedValueOnce([ready])
    .mockResolvedValueOnce([{ ...ready, availability: { kind: "needs-folder", repository: {} } }]);
  const listener = vi.fn();
  const unsubscribe = desktopChatMove(invoke, listen).subscribe(request.runId, listener);
  try {
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(1));
    applyAgentRunState("unrelated", "needs_input", "2026-12-10T10:01:00Z");
    expect(invoke).toHaveBeenCalledTimes(1);
    applyAgentRunState("sibling", "needs_input", "2026-12-10T10:01:00Z");
    await vi.waitFor(() => expect(listener).toHaveBeenLastCalledWith([ready]));
    finishInitial([]);
    membershipChanged();
    await vi.waitFor(() => expect(listener.mock.calls).toEqual([[[ready]], [[]]]));
    expect(invoke.mock.calls).toEqual(Array.from({ length: 3 }, () =>
      ["desktop_board_chat_move_targets", { runId: request.runId }]));
  } finally {
    unsubscribe();
  }
  await vi.waitFor(() => expect(stop).toHaveBeenCalledOnce());
});
