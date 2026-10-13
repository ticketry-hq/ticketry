import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useOnboardingTourStore } from "../app/onboarding/onboardingTourStore";
import { studioApolloClient } from "../shared/apollo/client";
import {
  DurableOnboardingBoundary,
  installBoundary,
  mountApplication,
  resetClientRuntime,
} from "./onboardingJourneyFixture";

const SETUP_CHOICE = "Set up Ticketry MCP for Claude Code and Codex";

async function startFromWelcome(boundary: DurableOnboardingBoundary) {
  installBoundary(boundary);
  mountApplication();
  expect(await screen.findByTestId("onboarding-welcome")).toBeVisible();
  return screen.findByRole("checkbox", { name: SETUP_CHOICE });
}

describe("global MCP setup during onboarding (CODING-2892)", () => {
  beforeEach(async () => {
    Element.prototype.scrollIntoView = vi.fn();
    localStorage.clear();
    await studioApolloClient().clearStore();
    resetClientRuntime();
  });

  afterEach(() => {
    cleanup();
  });

  it("[CODING-2892 A7] records an accepted setup and applies it once before the tour", async () => {
    const boundary = new DurableOnboardingBoundary();
    const choice = await startFromWelcome(boundary);

    expect(choice).toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Get started" }));

    await waitFor(() =>
      expect(useOnboardingTourStore.getState().step).toBe("module-create"),
    );
    expect(boundary.globalMcpSetupDecision).toBe("accepted");
    expect(boundary.globalMcpSetupApplications).toBe(1);
  });

  it("[CODING-2892 A8] records a skipped setup without asking the desktop to register", async () => {
    const boundary = new DurableOnboardingBoundary();
    const choice = await startFromWelcome(boundary);

    fireEvent.click(choice);
    expect(choice).not.toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Get started" }));

    await waitFor(() =>
      expect(useOnboardingTourStore.getState().step).toBe("module-create"),
    );
    expect(boundary.globalMcpSetupDecision).toBe("skipped");
    expect(boundary.globalMcpSetupApplications).toBe(0);
  });

  it("[CODING-2892 A9] keeps Welcome after a failed save and retries the same choice", async () => {
    const boundary = new DurableOnboardingBoundary();
    boundary.failNextGlobalMcpSetupSave = true;
    await startFromWelcome(boundary);

    fireEvent.click(screen.getByRole("button", { name: "Get started" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Global MCP setup could not be saved.",
    );
    expect(screen.getByTestId("onboarding-welcome")).toBeVisible();
    expect(boundary.globalMcpSetupDecision).toBeNull();
    expect(boundary.globalMcpSetupApplications).toBe(0);
    expect(useOnboardingTourStore.getState().step).toBe("inactive");

    fireEvent.click(screen.getByRole("button", { name: "Get started" }));

    await waitFor(() =>
      expect(useOnboardingTourStore.getState().step).toBe("module-create"),
    );
    expect(boundary.globalMcpSetupDecision).toBe("accepted");
    expect(boundary.globalMcpSetupApplications).toBe(1);
  });

  it("[CODING-2892 A10] restores a persisted skip after a restart and keeps it skipped", async () => {
    const boundary = new DurableOnboardingBoundary();
    boundary.globalMcpSetupDecision = "skipped";
    const choice = await startFromWelcome(boundary);

    await waitFor(() => expect(choice).not.toBeChecked());
    fireEvent.click(screen.getByRole("button", { name: "Get started" }));

    await waitFor(() =>
      expect(useOnboardingTourStore.getState().step).toBe("module-create"),
    );
    expect(boundary.globalMcpSetupDecision).toBe("skipped");
    expect(boundary.globalMcpSetupApplications).toBe(0);
  });
});
