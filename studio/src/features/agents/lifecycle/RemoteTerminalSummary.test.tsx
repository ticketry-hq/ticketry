import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../../shared/apollo/client";
import type { BoardRunLocation, RunRecord } from "../status";
import { useAgentStatusStore } from "../status/testStore";
import { RemoteTerminalSummary } from "./RemoteTerminalSummary";

const TASK = "8c11286d-d94e-45fd-8e52-c6c5cdb5c6b0";
const at = "2026-12-10T10:00:00Z";

function mini(lastKnown = false): BoardRunLocation {
  return {
    mac_id: "mini", mac_name: "Mini", person_id: "mina", person_name: "Mina",
    source_run_id: "source-run", remote: true, last_known: lastKnown,
    t3_environment_id: null, t3_thread_id: null,
  };
}

function terminal(id: string, overrides: Partial<RunRecord> = {}): RunRecord {
  return {
    agent_run_id: id, project_id: "project-1", task_id: TASK, module_id: "module-1",
    agent: "codex", scope: "task", host: "terminal", state: "working",
    started_at: at, updated_at: at, board_location: mini(), ...overrides,
  };
}

function show(...runs: RunRecord[]) {
  useAgentStatusStore.setState({
    projectId: "project-1",
    runs: Object.fromEntries(runs.map((run) => [run.agent_run_id, run])),
  });
  return render(<RemoteTerminalSummary taskId={TASK} />);
}

describe("RemoteTerminalSummary", () => {
  afterEach(async () => {
    cleanup();
    useAgentStatusStore.setState({ runs: {} });
    await resetStudioApolloClient();
  });

  it("shows a terminal on another Mac with its Mac and status and nothing else", () => {
    const { container } = show(terminal("board:mini:run-1"));
    expect(container).toHaveTextContent("Mini");
    expect(screen.getByLabelText("Agent is actively working")).toBeInTheDocument();
    expect(container).not.toHaveTextContent("Last known");
    expect(container).not.toHaveTextContent("Mina");
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByRole("link")).toBeNull();
  });

  it("marks the status last known while the owning Mac is unreachable", () => {
    const { container } = show(terminal("board:mini:run-1", { board_location: mini(true) }));
    expect(container).toHaveTextContent("Mini");
    expect(container).toHaveTextContent("Last known");
  });

  it("says Unknown when the remote status is not known", () => {
    const { container } = show(terminal("board:mini:run-1", { state: "unknown" }));
    expect(container).toHaveTextContent("MiniUnknown");
  });

  it("matches the task by its compact id", () => {
    const { container } = show(terminal("board:mini:run-1", { task_id: TASK.split("-").join("") }));
    expect(container).toHaveTextContent("Mini");
  });

  it("lists nothing for local, chat, other-task or ended runs", () => {
    const { container } = show(
      terminal("local-run", { board_location: null }),
      terminal("local-board-run", { board_location: { ...mini(), remote: false } }),
      terminal("board:mini:chat", { host: "t3_thread" }),
      terminal("board:mini:other", { task_id: "00000000-0000-4000-8000-000000000001" }),
      terminal("board:mini:module", { task_id: null }),
      terminal("board:mini:ended", { state: "exited" }),
    );
    expect(container).toBeEmptyDOMElement();
  });

  it("shows each remote terminal and follows a status change and its end", () => {
    const { container } = show(
      terminal("board:mini:run-1"),
      terminal("board:laptop:run-2", {
        state: "needs_input",
        board_location: { ...mini(), mac_id: "laptop", mac_name: "Laptop" },
      }),
    );
    expect(container).toHaveTextContent("Mini");
    expect(container).toHaveTextContent("Laptop");
    expect(screen.getByLabelText("Agent is waiting for your input")).toBeInTheDocument();

    act(() => useAgentStatusStore.getState().applyState("board:laptop:run-2", "exited", "2026-12-10T10:05:00Z"));
    expect(container).not.toHaveTextContent("Laptop");
    expect(container).toHaveTextContent("Mini");
  });
});
