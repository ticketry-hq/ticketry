import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import {
  clearProviderHolding,
  providerApi,
  providerCapability,
  setProviderCapabilities,
  terminalApi,
  workspaceView,
} from "./taskAgentLaunchAcceptanceHarness";
import { openTicketAgentPicker } from "./openTicketAgentPicker";

const taskContext = {
  kind: "task" as const,
  taskId: "task-1463",
  projectId: "project-1463",
  moduleId: "module-1463",
};

const renderWorkspace = () =>
  render(
    workspaceView({
      launchContext: taskContext,
      bucket: "task-1463",
      projectId: "project-1463",
      moduleId: "module-1463",
    }),
  );

describe("overhaul acceptance — provider catalog warm", () => {
  it("[overhaul-260] warms the provider catalog before the agent picker can open, so its first open is a usable provider list", async () => {
    clearProviderHolding();
    // Nothing but the warm may fill the list: the query the picker issues for
    // itself never lands, so whatever the first open shows came from the
    // workspace having warmed the catalog when the ticket opened.
    providerApi.getLaunchProviderCapabilities.mockReturnValue(new Promise(() => {}));
    providerApi.prefetchProviderCatalog.mockImplementation(() => {
      setProviderCapabilities([providerCapability("codex")]);
      providerApi.getLaunchProviderCapabilities.mockReturnValue(new Promise(() => {}));
    });

    renderWorkspace();

    // The ticket's workspace is open long before the picker, and warms from
    // there, so every route into the picker — the launch keys, a prompt-first
    // chain — finds the catalog loaded.
    expect(providerApi.prefetchProviderCatalog).toHaveBeenCalledTimes(1);

    openTicketAgentPicker(taskContext);
    const picker = await screen.findByRole("dialog", { name: "Select Agent" });
    expect(within(picker).queryByText("Loading providers…")).not.toBeInTheDocument();
    expect(within(picker).getByText("codex")).toBeVisible();

    // The list is actionable on that first open — confirm launches instead of
    // falling through an empty selection.
    fireEvent.keyDown(picker, { key: "Enter" });
    await waitFor(() =>
      expect(terminalApi.createTerminalRun).toHaveBeenCalledWith({
        agent: "codex",
        project_id: "project-1463",
        module_id: "module-1463",
        task_id: "task-1463",
        initial_prompt: null,
        is_planning: false,
        is_instant: false,
        instant_prompt: null,
      }),
    );
  });
});
