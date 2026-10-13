import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useOnboardingTourStore } from "../app/onboarding/onboardingTourStore";
import { initializeStudioRuntime, studioRuntime } from "../runtime";
import { studioApolloClient } from "../shared/apollo/client";
import {
  DurableOnboardingBoundary, installBoundary, mountApplication, resetClientRuntime,
} from "./onboardingJourneyFixture";

beforeEach(async () => {
  Element.prototype.scrollIntoView = vi.fn();
  localStorage.clear();
  await studioApolloClient().clearStore();
  resetClientRuntime();
});
afterEach(cleanup);

it("[overhaul-860] accepted onboarding reaches the tour while configured MCP heartbeat is pending", async () => {
  const boundary = new DurableOnboardingBoundary();
  installBoundary(boundary);
  let started = false;
  initializeStudioRuntime({
    ...studioRuntime(),
    applyGlobalMcpSetup: () => {
      started = true;
      return new Promise(() => {});
    },
  });
  mountApplication();
  expect(await screen.findByRole("checkbox", {
    name: "Set up Ticketry MCP for Claude Code and Codex",
  })).toBeChecked();
  fireEvent.click(screen.getByRole("button", { name: "Get started" }));
  await waitFor(() => expect(useOnboardingTourStore.getState().step).toBe("module-create"));
  expect(boundary.globalMcpSetupDecision).toBe("accepted");
  expect(started).toBe(true);
});
