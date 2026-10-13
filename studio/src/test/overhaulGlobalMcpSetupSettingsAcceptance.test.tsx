import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import { initializeStudioRuntime, studioRuntime, type GlobalMcpSetupResult } from "../runtime";
import { studioApolloClient } from "../shared/apollo/client";
import { installDesktopGraphQlRuntime } from "./desktopGraphQlRuntime";

function setting(decision: string | null) {
  return decision === null ? null : {
    __typename: "KeybindingSetting",
    scope: "host",
    key: "global_mcp_setup",
    value: { decision },
    updated_at: "2026-10-12T10:00:00Z",
  };
}

function installSettingsBoundary(initialDecision: string | null = "skipped") {
  let decision = initialDecision;
  const failure = { read: false, save: false, writes: 0 };
  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "LoadGlobalMcpSetupSetting") {
      if (failure.read) { failure.read = false; throw new Error("setting read failed"); }
      return { global_mcp_setup_setting: setting(decision) } as never;
    }
    if (operation === "UpdateGlobalMcpSetupSetting") {
      failure.writes += 1;
      if (failure.save) { failure.save = false; throw new Error("setting save failed"); }
      decision = (variables as { decision: string }).decision;
      return { update_global_mcp_setup_setting: setting(decision) } as never;
    }
    if (operation === "LoadProviderCatalog") {
      return { provider_catalog: {
        __typename: "ProviderCatalog", configurable_providers: [], providers: [],
        agent_models: [], reasoning_levels: [], global_default: null,
      } } as never;
    }
    return {} as never;
  });
  return failure;
}

async function openGlobalMcp() {
  const view = render(<SettingsModal />);
  fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
  await screen.findByRole("button", { name: "Set up global MCP" });
  return view;
}

describe("global MCP installation from Settings", () => {
  beforeEach(async () => {
    await studioApolloClient().clearStore();
    useModalStore.setState({ modalStack: [{ type: "settings" }], presentedNoticeIds: new Set() });
  });
  afterEach(cleanup);

  it("[overhaul-857] separates registration from live checking and reruns mixed provider connections", async () => {
    installSettingsBoundary();
    let finish = (_result: GlobalMcpSetupResult) => {};
    let installations = 0;
    let rechecks = 0;
    initializeStudioRuntime({
      ...studioRuntime(),
      applyGlobalMcpSetup: () => {
        installations += 1;
        return new Promise((resolve) => { finish = resolve; });
      },
      checkGlobalMcpConnections: () => {
        rechecks += 1;
        return new Promise((resolve) => { finish = resolve; });
      },
    });
    await openGlobalMcp();
    expect(screen.queryByRole("button", { name: "Check global MCP connections" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Set up global MCP" }));
    for (const name of ["Claude Code connection", "Codex connection"]) {
      expect(within(screen.getByRole("region", { name })).getByText("Checking connection…")).toBeVisible();
    }
    await waitFor(() => expect(installations).toBe(1));
    finish({ providers: [
      { provider: "claude", outcome: "unchanged", reason: null,
        connection: { outcome: "connected", reason: null } },
      { provider: "codex", outcome: "registered", reason: null,
        connection: { outcome: "failed", reason: "timeout" } },
    ] });
    expect(await screen.findByText("Connected")).toBeVisible();
    expect(within(screen.getByRole("region", { name: "Codex connection" })).getByText("Connection failed")).toBeVisible();
    expect(screen.getByText("The provider connection timed out. Keep Ticketry running, check the configured command, then check connections again.")).toBeVisible();
    expect(screen.getByText("Unchanged")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Check global MCP connections" }));
    expect(screen.getByRole("button", { name: "Checking global MCP connections…" })).toBeDisabled();
    expect(screen.queryByText("Connected")).toBeNull();
    finish({ providers: [
      { provider: "claude", outcome: "unchanged", reason: null,
        connection: { outcome: "failed", reason: "spawn_failed" } },
      { provider: "codex", outcome: "unchanged", reason: null,
        connection: { outcome: "connected", reason: null } },
    ] });
    expect(await screen.findByText("The configured MCP executable is unavailable. Reinstall or repair its path, then check connections again.")).toBeVisible();
    expect(within(screen.getByRole("region", { name: "Codex connection" })).getByText("Connected")).toBeVisible();
    expect(installations).toBe(1);
    expect(rechecks).toBe(1);
    expect(screen.queryByRole("region", { name: "Claude Code registration" })).toBeNull();
    expect(screen.queryByText("Unchanged")).toBeNull();
  });

  it("[overhaul-858] explains failed checks without exposing provider output and recovers with the same rerun", async () => {
    installSettingsBoundary("accepted");
    let attempts = 0;
    initializeStudioRuntime({
      ...studioRuntime(),
      checkGlobalMcpConnections: async () => {
        if (++attempts === 1) throw new Error("bridge stderr TOKEN=private-provider-secret");
        return { providers: [
          { provider: "claude", outcome: "unchanged", reason: null,
            connection: { outcome: "connected", reason: null } },
          { provider: "codex", outcome: "unchanged", reason: null,
            connection: { outcome: "failed", reason: "invalid_response" } },
        ] };
      },
    });
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
    fireEvent.click(await screen.findByRole("button", { name: "Check global MCP connections" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Global MCP connections could not be checked.");
    expect(screen.queryByText(/private-provider-secret/)).toBeNull();
    for (const name of ["Claude Code connection", "Codex connection"]) {
      expect(within(screen.getByRole("region", { name })).getByText("Connection failed")).toBeVisible();
    }
    fireEvent.click(screen.getByRole("button", { name: "Check global MCP connections" }));
    expect(await screen.findByText("Connected")).toBeVisible();
    expect(screen.getByText("The configured server returned an invalid Ticketry heartbeat. Check the provider's ticketry entry, then check connections again.")).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("[overhaul-859] reruns checks in browser development with explicit per-provider skips and no intent write", async () => {
    const boundary = installSettingsBoundary("accepted");
    initializeStudioRuntime({ ...studioRuntime(), platform: "browser",
      applyGlobalMcpSetup: undefined, checkGlobalMcpConnections: undefined });
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
    fireEvent.click(await screen.findByRole("button", { name: "Check global MCP connections" }));
    for (const name of ["Claude Code connection", "Codex connection"]) {
      const provider = await screen.findByRole("region", { name });
      expect(within(provider).getByText("Connection check skipped")).toBeVisible();
      expect(within(provider).getByText("Live connection checks are unavailable in development. Use installed Ticketry to check this provider.")).toBeVisible();
    }
    expect(screen.queryByText("Connected")).toBeNull();
    expect(screen.getByRole("button", { name: "Check global MCP connections" })).toBeEnabled();
    expect(boundary.writes).toBe(0);
    expect(screen.queryByRole("region", { name: "Claude Code registration" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Codex registration" })).toBeNull();
  });

  it("[overhaul-853] installs after skipped setup, shows progress and reads accepted intent after reopen", async () => {
    installSettingsBoundary();
    let complete = (_result: GlobalMcpSetupResult) => {};
    initializeStudioRuntime({
      ...studioRuntime(),
      applyGlobalMcpSetup: () => new Promise((resolve) => { complete = resolve; }),
    });
    const view = await openGlobalMcp();
    const install = screen.getByRole("button", { name: "Set up global MCP" });
    install.focus();
    expect(install).toHaveFocus();
    fireEvent.click(install);
    expect(screen.getByRole("status")).toHaveTextContent("Setting up global MCP…");
    expect(screen.getByRole("button", { name: "Setting up global MCP…" })).toBeDisabled();
    await waitFor(() => expect(screen.getByText(
      "Global MCP setup is enabled. Ticketry will retry registration when it starts.",
    )).toBeVisible());
    complete({ providers: [
      { provider: "claude", outcome: "registered", reason: null },
      { provider: "codex", outcome: "updated", reason: null },
    ] });
    expect(await screen.findByText("Registered")).toBeVisible();
    expect(screen.getByText("Updated")).toBeVisible();
    view.unmount();
    await studioApolloClient().clearStore();
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
    expect(await screen.findByRole("button", { name: "Retry global MCP setup" })).toBeEnabled();
    expect(screen.getByText(
      "Global MCP setup is enabled. Ticketry will retry registration when it starts.",
    )).toBeVisible();
  });

  it("[overhaul-854] explains partial failure and retries both providers after acceptance", async () => {
    installSettingsBoundary();
    let attempts = 0;
    initializeStudioRuntime({
      ...studioRuntime(),
      applyGlobalMcpSetup: async () => ({ providers: ++attempts === 1 ? [
        { provider: "claude", outcome: "registered", reason: null },
        { provider: "codex", outcome: "failed", reason: "locked" },
      ] : [
        { provider: "claude", outcome: "unchanged", reason: null },
        { provider: "codex", outcome: "registered", reason: null },
      ] }),
    });
    await openGlobalMcp();
    fireEvent.click(screen.getByRole("button", { name: "Set up global MCP" }));
    const claude = await screen.findByRole("region", { name: "Claude Code registration" });
    const codex = screen.getByRole("region", { name: "Codex registration" });
    expect(within(claude).getByText("Registered")).toBeVisible();
    expect(within(codex).getByText("Failed")).toBeVisible();
    expect(within(codex).getByText("Close the provider or other editor using its configuration, then retry setup.")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Retry global MCP setup" }));
    expect(await screen.findByText("Unchanged")).toBeVisible();
    expect(within(screen.getByRole("region", { name: "Codex registration" })).getByText("Registered")).toBeVisible();
    expect(screen.queryByText("Failed")).toBeNull();
  });

  it("[overhaul-855] persists acceptance in browser development and reports both providers skipped", async () => {
    installSettingsBoundary();
    initializeStudioRuntime({ ...studioRuntime(), platform: "browser", applyGlobalMcpSetup: undefined });
    const view = await openGlobalMcp();
    fireEvent.click(screen.getByRole("button", { name: "Set up global MCP" }));
    const claude = await screen.findByRole("region", { name: "Claude Code registration" });
    const codex = screen.getByRole("region", { name: "Codex registration" });
    for (const provider of [claude, codex]) {
      expect(within(provider).getByText("Skipped")).toBeVisible();
      expect(within(provider).getByText("Global registration is unavailable in development. Use installed Ticketry to register this provider.")).toBeVisible();
    }
    expect(screen.queryByText("Registered")).toBeNull();
    view.unmount();
    await studioApolloClient().clearStore();
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
    expect(await screen.findByRole("button", { name: "Retry global MCP setup" })).toBeEnabled();
  });

  it("[overhaul-856] recovers failed reads, saves and installer errors without claiming registration", async () => {
    const failure = installSettingsBoundary();
    failure.read = true;
    let installerFailed = true;
    initializeStudioRuntime({
      ...studioRuntime(),
      applyGlobalMcpSetup: async () => {
        if (installerFailed) { installerFailed = false; throw new Error("installer unavailable"); }
        return { providers: [
          { provider: "claude", outcome: "skipped", reason: "foreign_entry" },
          { provider: "codex", outcome: "skipped", reason: "provider_not_installed" },
        ] };
      },
    });
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole("tab", { name: "Global MCP" }));
    expect(await screen.findByText("Global MCP setup could not be loaded.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Set up global MCP" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Retry loading global MCP setup" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Set up global MCP" })).toBeEnabled());
    failure.save = true;
    fireEvent.click(screen.getByRole("button", { name: "Set up global MCP" }));
    expect(await screen.findByText("Global MCP setup could not be completed.")).toBeVisible();
    expect(screen.queryByText("setting save failed")).toBeNull();
    expect(screen.getByRole("button", { name: "Set up global MCP" })).toBeEnabled();
    expect(screen.queryByRole("region", { name: "Claude Code registration" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Set up global MCP" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Retry global MCP setup" })).toBeEnabled());
    expect(screen.getByText("Global MCP setup could not be completed.")).toBeVisible();
    expect(screen.queryByText("installer unavailable")).toBeNull();
    for (const name of ["Claude Code connection", "Codex connection"]) {
      expect(within(screen.getByRole("region", { name })).getByText("Connection failed")).toBeVisible();
    }
    expect(screen.getByRole("button", { name: "Retry global MCP setup" })).toBeEnabled();
    expect(screen.queryByText("Registered")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry global MCP setup" }));
    const claude = await screen.findByRole("region", { name: "Claude Code registration" });
    const codex = screen.getByRole("region", { name: "Codex registration" });
    expect(within(claude).getByText(/A user-authored ticketry entry was preserved/)).toBeVisible();
    expect(within(codex).getByText("Install this provider, then retry global MCP setup.")).toBeVisible();
    expect(screen.queryByText("Global MCP setup could not be completed.")).toBeNull();
  });
});
