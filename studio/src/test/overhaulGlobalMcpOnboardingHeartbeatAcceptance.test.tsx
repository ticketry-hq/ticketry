import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useOnboardingTourStore } from "../app/onboarding/onboardingTourStore";
import { initializeStudioRuntime, studioRuntime } from "../runtime";
import type { GlobalMcpSetupResult } from "../runtime";
import ToastHost from "../app/shell/ToastHost";
import { useToastStore } from "../app/shell/toastStore";
import { studioApolloClient } from "../shared/apollo/client";
import {
  DurableOnboardingBoundary, installBoundary, mountApplication, resetClientRuntime,
} from "./onboardingJourneyFixture";

async function clickGetStarted() {
  const button = await waitFor(() => {
    const button = screen.getByRole("button", { name: "Get started" });
    expect(button).toBeEnabled();
    return button;
  });
  fireEvent.click(button);
}

beforeEach(async () => {
  Element.prototype.scrollIntoView = vi.fn();
  localStorage.clear();
  await studioApolloClient().clearStore();
  resetClientRuntime();
  useToastStore.setState({ toasts: [] });
});

it.each(["heartbeat", "registration"] as const)("[overhaul-868] reports mixed MCP %s results after onboarding has continued", async (failure) => {
  const boundary = new DurableOnboardingBoundary();
  installBoundary(boundary);
  let finish!: (result: GlobalMcpSetupResult) => void;
  initializeStudioRuntime({
    ...studioRuntime(),
    applyGlobalMcpSetup: () => new Promise((resolve) => { finish = resolve; }),
  });
  mountApplication();
  render(<ToastHost />);
  await clickGetStarted();
  await waitFor(() => expect(useOnboardingTourStore.getState().step).toBe("module-create"));
  finish({ providers: [
    { provider: "claude", outcome: "unchanged", reason: null, connection: { outcome: "connected", reason: null } },
    failure === "heartbeat"
      ? { provider: "codex", outcome: "unchanged", reason: null, connection: { outcome: "failed", reason: "timeout" } }
      : { provider: "codex", outcome: "failed", reason: "locked", connection: { outcome: "skipped", reason: "registration_refused" } },
  ] });
  const feedback = await screen.findByTestId("toast-error");
  expect(feedback).toHaveTextContent("Claude Code: Connected");
  expect(feedback).toHaveTextContent("Codex: Failed");
  expect(feedback).toHaveTextContent(failure === "heartbeat" ? "timed out" : "retry setup");
  expect(feedback).toHaveTextContent("Settings → Global MCP");
  expect(boundary.globalMcpSetupDecision).toBe("accepted");
});

it("[overhaul-869] reports an onboarding MCP check rejection without exposing provider output", async () => {
  const boundary = new DurableOnboardingBoundary();
  installBoundary(boundary);
  initializeStudioRuntime({
    ...studioRuntime(),
    applyGlobalMcpSetup: async () => { throw new Error("private provider output"); },
  });
  mountApplication();
  render(<ToastHost />);
  await clickGetStarted();
  await waitFor(() => expect(useOnboardingTourStore.getState().step).toBe("module-create"));
  expect(await screen.findByTestId("toast-error")).toHaveTextContent("Global MCP setup could not be checked");
  expect(screen.getByTestId("toast-error")).toHaveTextContent("Settings → Global MCP");
  expect(screen.queryByText(/private provider output/)).not.toBeInTheDocument();
  expect(boundary.globalMcpSetupDecision).toBe("accepted");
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
  await clickGetStarted();
  await waitFor(() => expect(useOnboardingTourStore.getState().step).toBe("module-create"));
  expect(boundary.globalMcpSetupDecision).toBe("accepted");
  expect(started).toBe(true);
});
