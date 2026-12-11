import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { editionAcceptanceFixture } from "./editionAcceptanceFixture";
import { getStorySprintFilterIntent, setStorySprintFilterIntent } from "../features/work-items";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import { useTerminalStore } from "../features/agents/terminal/appNavigation";
import { loadXtermTerminal } from "../features/agents/terminal/xtermTerminalLoader";
import { AGENT_RUN_ACTIONS, studioKeymapRegistry } from "../app/navigation/keymapRegistry";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";

type Execute = ReturnType<typeof editionAcceptanceFixture>["execute"];

// The run reveal exercises retained terminal ownership in the same way as
// the Core edition fixture. The renderer has its own browser acceptance.
vi.mock("../features/agents/terminal/XtermTerminal", () => ({ XtermTerminal: () => null }));
beforeEach(async () => { await loadXtermTerminal(); });

/** Holds the first matching request until released; the rest of the boundary stays real. */
function holdOnce(f: ReturnType<typeof editionAcceptanceFixture>, matches: (operation: string, variables: unknown) => boolean) {
  let release!: () => void;
  let held = false;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  const execute: Execute = async (document, variables) => {
    if (!held && matches(documentOperationName(document), variables)) {
      held = true;
      await gate;
    }
    return f.execute(document, variables);
  };
  return { execute, held: () => held, release };
}

/** A durable task run with its retained terminal session for one Story. */
function seedRetainedRun(moduleId: string, taskId: string) {
  useTerminalStore.setState({ sessions: { "viewer-retained": {
    sessionId: "viewer-retained", taskId, projectId: "project-1", moduleId, agent: "codex",
    status: "ready", transport: "ready", isPlanning: false, isInstant: false, initialPrompt: null, agentRunId: "run-retained",
  } }, sessionByRun: { "run-retained": "viewer-retained" } });
  useAgentStatusStore.setState({ runs: { "run-retained": {
    agent_run_id: "run-retained", project_id: "project-1", task_id: taskId, module_id: moduleId,
    agent: "codex", scope: "task", state: "working", updated_at: "2026-01-01",
  } } });
}

async function revealWhileHeld(hold: ReturnType<typeof holdOnce>) {
  let pending!: Promise<boolean>;
  act(() => { pending = studioKeymapRegistry.dispatch(AGENT_RUN_ACTIONS.focusAgentRun, { runId: "run-retained" }); });
  await waitFor(() => expect(hold.held()).toBe(true));
  act(() => setStorySprintFilterIntent("project-1", { mode: "id", sprintId: "sprint-24" }));
  let revealed: boolean | undefined;
  await act(async () => { hold.release(); revealed = await pending; });
  return revealed;
}

function expectRetainedRunRevealed(moduleId: string, taskId: string) {
  const workspace = useClientStore.getState();
  expect(workspace.selectedModuleId).toBe(moduleId);
  expect(workspace.selectedTaskId).toBe(taskId);
  expect(workspace.workspaces[taskId]?.active).toBe("terminal");
  expect(workspace.editViewBodyEngaged).toBe(true);
  expect(useTerminalStore.getState().sessionByRun["run-retained"]).toBe("viewer-retained");
  expect(Object.keys(useTerminalStore.getState().sessions)).toEqual(["viewer-retained"]);
  expect(useAgentStatusStore.getState().runs["run-retained"]?.state).toBe("working");
}

it("[overhaul-847] Pocock completes a run reveal when hidden sprint intent changes during the run module's cold read", async () => {
  const f = editionAcceptanceFixture();
  setStorySprintFilterIntent("project-1", { mode: "id", sprintId: "sprint-25" });
  const hold = holdOnce(f, (operation, variables) => operation === "WorkTrackerModuleOpen"
    && (variables as { moduleId?: string }).moduleId === "module-3");
  f.mount({ graphQlExecute: hold.execute });
  await screen.findByRole("treeitem", { name: /Roadmap current story/ });
  act(() => seedRetainedRun("module-3", "release-25"));
  expect(await revealWhileHeld(hold)).toBe(true);
  expectRetainedRunRevealed("module-3", "release-25");
  expect(getStorySprintFilterIntent("project-1")).toEqual({ mode: "id", sprintId: "sprint-24" });
  expect(f.calls.filter(({ operation }) => /Sprint|PlanWorkItem|Delete|Terminate/.test(operation)
    && !["PlanningGraph", "SprintGoals", "SprintSuggestions", "SprintSuggestionExecution"].includes(operation))).toEqual([]);
});

it("[overhaul-848] Pocock reveals a run in a hidden tab through its restoring write despite a hidden sprint intent change, keeping run and terminal identity", async () => {
  const f = editionAcceptanceFixture();
  const hold = holdOnce(f, (operation) => operation === "UpdateWorkTrackerModulePresentation");
  f.mount({ graphQlExecute: hold.execute });
  await screen.findByRole("treeitem", { name: /Roadmap current story/ });
  act(() => seedRetainedRun("module-2", "bugs-24"));
  expect(await revealWhileHeld(hold)).toBe(true);
  expectRetainedRunRevealed("module-2", "bugs-24");
  expect(f.presentations.find((row) => row.module_id === "module-2")!.tab_hidden).toBe(false);
  expect(await screen.findByRole("tab", { name: "bugs" })).toHaveAttribute("aria-selected", "true");
  expect(getStorySprintFilterIntent("project-1")).toEqual({ mode: "id", sprintId: "sprint-24" });
});
