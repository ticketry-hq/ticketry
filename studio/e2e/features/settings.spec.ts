import { LoadRemoteLaunchSettingDocument } from "../../src/features/board-sharing/generated/remoteLaunchConsent.documents";
import { expect, test } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import {
  captureLegacyProductApiRequests,
  configureCodexDefault,
  getProviderCatalog,
  graphql,
} from "../support";
import { LoadInstantLaunchSettingDocument, UpdateInstantLaunchDefaultHostDocument } from "../../src/features/settings/generated/instantLaunch.documents";
import {
  LoadGlobalMcpSetupSettingDocument,
  UpdateGlobalMcpSetupSettingDocument,
} from "../../src/features/global-mcp/generated/globalMcpSetup.documents";
import {
  cleanupWorkItemsFixture,
  names,
  openFeatureModule as openModule,
  seedProject,
} from "../work-items-migration-support";
import { failGraphqlOperation, holdGraphqlOperation } from "../graphql-failure-injection";
import { LoadBackgroundSettingDocument, UpdateBackgroundSettingDocument } from "../../src/features/settings/generated/background.documents";
import { mockBoardSharing } from "../board-sharing-support";
import { openSettings, readPersistedModelSettings } from "../settings-support";
import { chatHostCases } from "../chat-host-support";
import { chatHostInstallCases } from "../chat-host-install-support";
import { emitControlledStatus, installControlledStatusFeed } from "../status-feed-support";

const CHANGED_PROVIDER = "claude";
const CHANGED_MODEL = "opus";
const CHANGED_REASONING = "high";
const onOff = (active: boolean) => active ? "On" : "Off";

async function globalMcpSetupDecision(request: Parameters<typeof graphql>[0]) {
  const setting = (await graphql(request, LoadGlobalMcpSetupSettingDocument, {}))
    .global_mcp_setup_setting;
  return (setting?.value as { decision?: string } | null)?.decision ?? null;
}

featureSuite("settings", { isolation: "case" }, () => {
  let legacyProductApiRequests: string[] = [];

  test.beforeAll(async ({ request }) => {
    await seedProject(request);
    await configureCodexDefault(request);
  });
  test.afterAll(cleanupWorkItemsFixture);

  test.beforeEach(async ({ page }) => {
    legacyProductApiRequests = captureLegacyProductApiRequests(page);
  });

  test.afterEach(async () => {
    expect(legacyProductApiRequests).toEqual([]);
  });

  test("saves the Mac's background switch across reload", { tag: "@case-settings-background" }, async ({ page, request }) => {
    await openModule(page, names.module);
    await openSettings(page);
    await page.getByRole("tab", { name: "Startup", exact: true }).click();
    const toggle = page.getByRole("switch", { name: "Keep Ticketry running in the background" });
    await expect(toggle).not.toHaveAttribute("aria-disabled", "true");
    await expect(toggle).not.toBeChecked();
    await toggle.press("Space");
    await expect(toggle).toBeChecked();
    await expect.poll(async () => (await graphql(request, LoadBackgroundSettingDocument, {})).background_setting?.value).toBe(true);
    await page.reload();
    await openSettings(page);
    await page.getByRole("tab", { name: "Startup", exact: true }).click();
    await expect(toggle).toBeChecked();
    await toggle.click();
    await expect.poll(async () => (await graphql(request, LoadBackgroundSettingDocument, {})).background_setting?.value).toBe(false);
  });

  test("explains and reads the background setting enabled by board sharing", { tag: "@case-settings-background-on-sharing" }, async ({ page, request }) => {
    const readBackground = async () =>
      (await graphql(request, LoadBackgroundSettingDocument, {})).background_setting?.value === true;

    await mockBoardSharing(page, undefined, undefined, async () => {
      await graphql(request, UpdateBackgroundSettingDocument, { enabled: true });
    });
    await openModule(page, names.module);
    const settings = await openSettings(page);
    const startup = settings.getByRole("tab", { name: "Startup", exact: true });
    const toggle = settings.getByRole("switch", { name: "Keep Ticketry running in the background" });
    await startup.click();
    await expect(toggle).not.toHaveAttribute("aria-disabled", "true");
    await expect(toggle).not.toBeChecked();
    await settings.getByRole("tab", { name: "Board sharing", exact: true }).click();

    const sharing = settings.getByRole("switch", { name: "Share this board" });
    const confirmation = settings.getByRole("form", { name: "Turn sharing on" });
    await sharing.click();
    await expect(confirmation.getByText("Keep Ticketry running in the background")).toBeVisible();
    expect(await readBackground()).toBe(false);
    await confirmation.getByRole("button", { name: "Cancel" }).click();
    await expect(confirmation).toHaveCount(0);
    expect(await readBackground()).toBe(false);

    await sharing.click();
    await confirmation.getByRole("textbox", { name: "Name" }).fill("Alice");
    await confirmation.getByRole("button", { name: "Turn sharing on" }).click();
    await expect(settings.getByText("Sharing is on for this Mac.")).toBeVisible();
    await expect.poll(readBackground).toBe(true);
    await startup.click();
    await expect(toggle).toBeChecked();
  });

  test("saves launch consent on this Mac even with sharing off", { tag: "@case-settings-remote-launch-consent" }, async ({ page, request }) => {
    await openModule(page, names.module);
    await openSettings(page);
    await page.getByRole("tab", { name: "Board sharing", exact: true }).click();
    const toggle = page.getByRole("switch", { name: "Accept launches from other machines" });
    await expect(toggle).toBeEnabled();
    await expect(toggle).not.toBeChecked();
    await toggle.press("Space");
    await expect(toggle).toBeChecked();
    await expect.poll(async () => (await graphql(request, LoadRemoteLaunchSettingDocument, {})).remote_launch_setting?.value).toBe(true);
    await page.reload();
    await openSettings(page);
    await page.getByRole("tab", { name: "Board sharing", exact: true }).click();
    await expect(toggle).toBeChecked();
    await toggle.press("Space");
    await expect(toggle).not.toBeChecked();
    await expect.poll(async () => (await graphql(request, LoadRemoteLaunchSettingDocument, {})).remote_launch_setting?.value).toBe(false);
  });

  test("enables skipped global MCP setup from Settings and preserves acceptance after reload", { tag: "@case-settings-global-mcp-install" }, async ({
    page,
    request,
  }) => {
    // Onboarding's skip case proves the first-run choice; seed that same
    // persisted decision through its restricted public write in this profile.
    await graphql(request, UpdateGlobalMcpSetupSettingDocument, { decision: "skipped" });
    await openModule(page, names.module);
    let dialog = await openSettings(page);
    const tab = dialog.getByRole("tab", { name: "Global MCP", exact: true });
    await tab.focus();
    await page.keyboard.press("Enter");
    let panel = dialog.getByRole("region", { name: "Global MCP setup", exact: true });
    await expect(panel).toBeVisible();
    let install = panel.getByRole("button", { name: "Set up global MCP", exact: true });
    await expect(install).toBeEnabled();
    expect(await globalMcpSetupDecision(request)).toBe("skipped");

    // Visiting and dismissing the panel does not accept the setup choice.
    await dialog.getByRole("button", { name: "Close dialog" }).click();
    expect(await globalMcpSetupDecision(request)).toBe("skipped");
    dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Global MCP", exact: true }).click();
    panel = dialog.getByRole("region", { name: "Global MCP setup", exact: true });
    install = panel.getByRole("button", { name: "Set up global MCP", exact: true });
    await expect(install).toBeEnabled();

    const pending = await holdGraphqlOperation(page, "UpdateGlobalMcpSetupSetting");
    await install.focus();
    await page.keyboard.press("Enter");
    await pending.held;
    await expect(panel.getByRole("status")).toContainText("Setting up global MCP…");
    await expect(panel.getByRole("button", { name: "Setting up global MCP…", exact: true }))
      .toBeDisabled();
    expect(await globalMcpSetupDecision(request)).toBe("skipped");
    await pending.release();
    await expect(panel).toContainText("Global MCP setup is enabled.");
    await expect.poll(() => globalMcpSetupDecision(request)).toBe("accepted");

    // Browser development records intent but cannot touch real provider files.
    for (const provider of ["Claude Code", "Codex"]) {
      const result = panel.getByRole("region", { name: `${provider} registration`, exact: true });
      await expect(result).toContainText("Skipped");
      await expect(result).toContainText("Global registration is unavailable in development. Use installed Ticketry to register this provider.");
    }
    await expect(panel.getByRole("button", { name: "Retry global MCP setup", exact: true }))
      .toBeEnabled();

    await page.reload();
    dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Global MCP", exact: true }).click();
    await expect(dialog.getByRole("region", { name: "Global MCP setup", exact: true }))
      .toContainText("Global MCP setup is enabled.");
    await expect(dialog.getByRole("button", { name: "Retry global MCP setup", exact: true }))
      .toBeEnabled();
    expect(await globalMcpSetupDecision(request)).toBe("accepted");
  });

  test("recovers a failed global MCP decision read and save without losing the previous choice", { tag: "@case-settings-global-mcp-retry" }, async ({
    page,
    request,
  }) => {
    await graphql(request, UpdateGlobalMcpSetupSettingDocument, { decision: "skipped" });
    await openModule(page, names.module);
    const releaseRead = await failGraphqlOperation(page, "LoadGlobalMcpSetupSetting");
    const dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Global MCP", exact: true }).click();
    const panel = dialog.getByRole("region", { name: "Global MCP setup", exact: true });
    await expect(panel).toContainText("Global MCP setup could not be loaded.");
    expect(await globalMcpSetupDecision(request)).toBe("skipped");
    await releaseRead();
    await panel.getByRole("button", { name: "Retry loading global MCP setup", exact: true }).click();
    const install = panel.getByRole("button", { name: "Set up global MCP", exact: true });
    await expect(install).toBeEnabled();

    const releaseSave = await failGraphqlOperation(page, "UpdateGlobalMcpSetupSetting");
    await install.click();
    await expect(panel).toContainText("Global MCP setup could not be completed.");
    await expect(install).toBeEnabled();
    expect(await globalMcpSetupDecision(request)).toBe("skipped");
    await expect(panel.getByRole("region", { name: "Claude Code registration", exact: true }))
      .toHaveCount(0);
    await expect(panel.getByRole("region", { name: "Codex registration", exact: true }))
      .toHaveCount(0);

    await releaseSave();
    await install.click();
    await expect(panel).toContainText("Global MCP setup is enabled.");
    await expect.poll(() => globalMcpSetupDecision(request)).toBe("accepted");
    const retry = panel.getByRole("button", { name: "Retry global MCP setup", exact: true });
    await expect(retry).toBeEnabled();
    await retry.click();
    for (const provider of ["Claude Code", "Codex"]) {
      const result = panel.getByRole("region", { name: `${provider} registration`, exact: true });
      await expect(result).toContainText("Skipped");
      await expect(result).toContainText("Global registration is unavailable in development. Use installed Ticketry to register this provider.");
    }
    expect(await globalMcpSetupDecision(request)).toBe("accepted");
    await page.reload();
    const reopened = await openSettings(page);
    await reopened.getByRole("tab", { name: "Global MCP", exact: true }).click();
    await expect(reopened).toContainText("Global MCP setup is enabled.");
    await expect(reopened.getByRole("button", { name: "Retry global MCP setup", exact: true }))
      .toBeEnabled();
    expect(await globalMcpSetupDecision(request)).toBe("accepted");
  });

  test("reruns global MCP connection checks from Settings and reports development exclusions separately", { tag: "@case-settings-global-mcp-connection-check" }, async ({ page, request }) => {
    await graphql(request, UpdateGlobalMcpSetupSettingDocument, { decision: "accepted" });
    await openModule(page, names.module);
    let dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Global MCP", exact: true }).click();
    let panel = dialog.getByRole("region", { name: "Global MCP setup", exact: true });
    let check = panel.getByRole("button", { name: "Check global MCP connections", exact: true });
    await expect(check).toBeEnabled();
    await check.focus();
    await page.keyboard.press("Enter");
    for (const provider of ["Claude Code", "Codex"]) {
      const connection = panel.getByRole("region", { name: `${provider} connection`, exact: true });
      await expect(connection).toContainText("Connection check skipped");
      await expect(connection).toContainText("Live connection checks are unavailable in development. Use installed Ticketry to check this provider.");
      await expect(connection).not.toContainText("Connected");
    }
    await expect(check).toBeEnabled();
    expect(await globalMcpSetupDecision(request)).toBe("accepted");

    // A connection check is transient feedback, while accepted intent persists.
    await page.reload();
    dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Global MCP", exact: true }).click();
    panel = dialog.getByRole("region", { name: "Global MCP setup", exact: true });
    check = panel.getByRole("button", { name: "Check global MCP connections", exact: true });
    await expect(check).toBeEnabled();
    await check.click();
    await expect(panel.getByRole("region", { name: "Claude Code connection", exact: true }))
      .toContainText("Connection check skipped");
    await expect(panel.getByRole("region", { name: "Codex connection", exact: true }))
      .toContainText("Connection check skipped");
    expect(await globalMcpSetupDecision(request)).toBe("accepted");
  });

  test("persists a Models settings change into the state database", { tag: "@case-settings-models-database" }, async ({
    page,
  }) => {
    await page.goto("/");

    await page.getByRole("button", { name: "Open Settings" }).click();
    const dialog = page.getByRole("dialog", { name: "Studio settings" });
    await expect(dialog.getByRole("region", { name: "Model configuration" }))
      .toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Agent/provider" }))
      .toHaveValue("codex");

    await dialog.getByRole("checkbox", { name: `Activate ${CHANGED_PROVIDER}` })
      .setChecked(true);
    // Choosing a provider clears the dependent model and reasoning fields, so the
    // three controls have to be set in that order.
    await dialog.getByRole("combobox", { name: "Agent/provider" })
      .selectOption(CHANGED_PROVIDER);
    // Model is now a catalog select rather than a free-text datalist input.
    await dialog.getByRole("combobox", { name: "Model" })
      .selectOption(CHANGED_MODEL);
    await dialog.getByRole("combobox", { name: "Reasoning" })
      .selectOption(CHANGED_REASONING);
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");

    const persisted = readPersistedModelSettings({
      provider: CHANGED_PROVIDER,
      model: CHANGED_MODEL,
      reasoning: CHANGED_REASONING,
    });
    expect(persisted.mismatches).toEqual([]);
    expect(persisted.global_default).toEqual({
      provider: CHANGED_PROVIDER,
      profile: null,
      model: CHANGED_MODEL,
      reasoning: CHANGED_REASONING,
    });

    // The stored row is what a fresh client reads back.
    await page.reload();
    await page.getByRole("button", { name: "Open Settings" }).click();
    await expect(dialog.getByRole("combobox", { name: "Agent/provider" }))
      .toHaveValue(CHANGED_PROVIDER);
    await expect(dialog.getByRole("combobox", { name: "Model" }))
      .toHaveValue(CHANGED_MODEL);
    await expect(dialog.getByRole("combobox", { name: "Reasoning" }))
      .toHaveValue(CHANGED_REASONING);
    await dialog.getByRole("button", { name: "Close dialog" }).click();
  });

  test("loads and edits every Settings section without stale endpoints", { tag: "@case-settings-every-section" }, async ({
    page,
  }) => {
    await openModule(page, names.module);
    let dialog = await openSettings(page);
    await expect(dialog.getByRole("heading", { name: "Models" })).toBeVisible();
    await expect(dialog.getByText("HTTP 404", { exact: false })).toHaveCount(0);
    await expect(dialog.getByRole("region", { name: "Model configuration" }))
      .toBeVisible();
    await expect(dialog.getByRole("checkbox", { name: "Activate codex" }))
      .toBeChecked();
    await expect(dialog.getByRole("combobox", { name: "Agent/provider" }))
      .toHaveValue("codex");
    // An input backed by a datalist exposes the ARIA combobox role.
    await expect(dialog.getByRole("combobox", { name: "Model" }))
      .toHaveValue("gpt-5.4");
    await expect(dialog.getByRole("combobox", { name: "Reasoning" }))
      .toHaveValue("medium");

    const claude = dialog.getByRole("checkbox", { name: "Activate claude" });
    const claudeWasActive = await claude.isChecked();
    await claude.setChecked(!claudeWasActive);
    await expect(dialog.getByText("1 unsaved change", { exact: true })).toBeVisible();
    await dialog.getByRole("button", { name: "Discard" }).click();
    await expect(claude).toBeChecked({ checked: claudeWasActive });
    await claude.setChecked(!claudeWasActive);
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");

    await dialog.getByRole("tab", { name: "Keyboard shortcuts" }).click();
    await expect(dialog.getByRole("heading", { name: "Keyboard shortcuts" }))
      .toBeVisible();
    await dialog.getByRole("button", { name: "Close dialog" }).click();

    dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Models" }).click();
    await expect(dialog.getByRole("checkbox", { name: "Activate claude" }))
      .toBeChecked({ checked: !claudeWasActive });
    await dialog.getByRole("checkbox", { name: "Activate claude" })
      .setChecked(claudeWasActive);
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");
    await dialog.getByRole("button", { name: "Close dialog" }).click();
  });
  test("opens Settings from the footer and keymap, switches every section and closes by button, Escape and backdrop", { tag: "@case-settings-sections-entry-and-close" }, async ({
    page,
  }) => {
    await openModule(page, names.module);
    const opener = page.getByRole("button", { name: "Open Settings" });
    const dialog = page.getByRole("dialog", { name: "Studio settings" });
    const sections = dialog.getByRole("tablist", { name: "Settings sections" });
    const focusInside = () => dialog.evaluate((element) =>
      element.contains(document.activeElement));

    await opener.click();
    await expect(dialog).toBeVisible();
    await expect(sections.getByRole("tab", { name: "Models" }))
      .toHaveAttribute("aria-selected", "true");
    for (const section of ["Conversations", "Keyboard shortcuts", "App updates", "Global MCP", "Phone and iPad", "Models"]) {
      await sections.getByRole("tab", { name: section }).click();
      await expect(sections.getByRole("tab", { name: section }))
        .toHaveAttribute("aria-selected", "true");
      await expect(dialog.getByRole("heading", { name: section, exact: true }))
        .toBeVisible();
      if (section === "App updates") {
        await expect(dialog.getByText("Updates are managed by the desktop app."))
          .toBeVisible();
      }
      if (section === "Phone and iPad") {
        await expect(dialog.getByText("Phone pairing needs the Ticketry desktop app."))
          .toBeVisible();
      }
    }
    // Tab focus stays inside the modal in both directions.
    expect(await focusInside()).toBe(true);
    for (const key of ["Shift+Tab", "Shift+Tab", "Tab", "Tab", "Tab"]) {
      await page.keyboard.press(key);
      expect(await focusInside()).toBe(true);
    }

    await dialog.getByRole("button", { name: "Close dialog" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(opener).toBeFocused();

    // The default `settings` binding is E outside an editable field.
    await page.keyboard.press("e");
    await expect(dialog).toBeVisible();
    await expect(sections.getByRole("tab", { name: "Models" }))
      .toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("e");
    await expect(page.getByRole("dialog", { name: "Studio settings" })).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);

    await opener.click();
    await sections.getByRole("tab", { name: "Keyboard shortcuts" }).click();
    // The backdrop is the overlay outside the centred card.
    await page.mouse.click(4, 4);
    await expect(dialog).toHaveCount(0);

    // The section choice is not remembered; Settings reopens on Models.
    await opener.click();
    await expect(sections.getByRole("tab", { name: "Models" }))
      .toHaveAttribute("aria-selected", "true");
    await expect(dialog.getByRole("region", { name: "Model configuration" }))
      .toBeVisible();
  });

  test("refuses deactivating the launch default provider until the default is repointed", { tag: "@case-settings-default-provider-guard" }, async ({
    page,
    request,
  }) => {
    await openModule(page, names.module);
    const dialog = await openSettings(page);
    const codex = dialog.getByRole("checkbox", { name: "Activate codex" });
    const claude = dialog.getByRole("checkbox", { name: "Activate claude" });
    const provider = dialog.getByRole("combobox", { name: "Agent/provider" });
    await expect(provider).toHaveValue("codex");

    await codex.click();
    await expect(dialog).toContainText(
      "Repoint the launch default before deactivating codex.",
    );
    await expect(codex).toBeChecked();
    await expect(dialog.getByText("No unsaved changes", { exact: true })).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Save changes" })).toBeDisabled();

    await claude.setChecked(true);
    await provider.selectOption("claude");
    await codex.setChecked(false);
    await expect(codex).not.toBeChecked();
    await expect(dialog).not.toContainText("Repoint the launch default");
    await expect(dialog.getByRole("button", { name: "Save changes" })).toBeEnabled();

    await dialog.getByRole("button", { name: "Discard" }).click();
    await expect(codex).toBeChecked();
    await expect(provider).toHaveValue("codex");
    await expect(dialog.getByText("No unsaved changes", { exact: true })).toBeVisible();

    const stored = await getProviderCatalog(request);
    expect(stored.global_default?.provider).toBe("codex");
    expect(stored.configurable_providers.find((row) => row.slug === "codex")?.activated)
      .toBe(true);
  });

  test("reports a failed Models catalog read and recovers on reopening Settings", { tag: "@case-settings-models-load-recovery" }, async ({ page, request }) => {
    // ProjectOpen includes provider_catalog too. Hold that real bootstrap read
    // so the failed catalog query cannot be answered from normalized cache.
    const bootstrap = await holdGraphqlOperation(page, "WorkTrackerProjectOpen");
    const release = await failGraphqlOperation(page, "LoadProviderCatalog");
    await page.goto("/");
    await bootstrap.held;
    await page.getByRole("button", { name: "Open Settings", exact: true }).click();
    let dialog = page.getByRole("dialog", { name: "Studio settings" });
    await expect(dialog.getByRole("alert")).toBeVisible();
    await expect(dialog.getByRole("alert")).not.toBeEmpty();
    await expect(dialog.getByRole("button", { name: "Save changes" })).toBeDisabled();
    await expect(dialog.getByRole("log", { name: "Applied changes" }))
      .toHaveText("No changes yet.");
    expect((await getProviderCatalog(request)).global_default?.provider).toBe("codex");

    await release();
    await bootstrap.release();
    await dialog.getByRole("button", { name: "Close dialog" }).click();
    await page.getByRole("tab", { name: names.module, exact: true }).click();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    dialog = await openSettings(page);
    await expect(dialog.getByRole("combobox", { name: "Agent/provider" }))
      .toHaveValue("codex");
    await expect(dialog.getByRole("combobox", { name: "Model" }))
      .toHaveValue("gpt-5.4");
    await expect(dialog.getByRole("alert")).toHaveCount(0);
  });

  test("opens and closes Settings during connecting and unavailable startup and recovers the workspace", { tag: "@case-settings-startup-entry" }, async ({ page }) => {
    let releaseConnecting!: () => void;
    const connecting = new Promise<void>((resolve) => { releaseConnecting = resolve; });
    const hold = async (route: import("@playwright/test").Route) => {
      await connecting;
      await route.continue();
    };
    await page.route("**/graphql", hold);
    try {
      await page.goto("/");
      await expect(page.getByText("One moment…", { exact: true })).toBeVisible();
      await page.getByRole("button", { name: "Open Settings", exact: true }).click();
      const dialog = page.getByRole("dialog", { name: "Studio settings" });
      await expect(dialog).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(dialog).toHaveCount(0);
      await expect(page.getByText("One moment…", { exact: true })).toBeVisible();
    } finally {
      releaseConnecting();
    }
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
    await page.unroute("**/graphql", hold);

    const unavailable = async (route: import("@playwright/test").Route) => { await route.abort(); };
    await page.route("**/graphql", unavailable);
    await page.reload();
    await expect(page.getByText("The local server is not running.")).toBeVisible();
    await page.getByRole("button", { name: "Open Settings", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Studio settings" });
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Close dialog" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText("The local server is not running.")).toBeVisible();
    await page.unroute("**/graphql", unavailable);
    await page.getByRole("button", { name: "Retry", exact: true }).click();
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
  });

  test("registers, selects and removes a Codex profile name and saves the default", { tag: "@case-settings-codex-profiles" }, async ({
    page,
    request,
  }) => {
    const profileName = "e2e-work";
    await openModule(page, names.module);
    let dialog = await openSettings(page);
    const removeButtons = () => dialog.getByRole("button", { name: /^Remove Codex profile / });
    const newProfile = dialog.getByRole("textbox", { name: "New Codex profile" });
    const add = dialog.getByRole("button", { name: "Add", exact: true });

    await expect(removeButtons()).toHaveCount(0);
    await expect(add).toBeDisabled();
    await newProfile.fill(profileName);
    await add.click();
    await newProfile.fill(` ${profileName} `);
    await add.click();
    await expect(removeButtons()).toHaveCount(1);
    await expect(dialog.getByRole("button", { name: `Remove Codex profile ${profileName}` }))
      .toBeVisible();

    await dialog.getByRole("combobox", { name: "Codex profile" }).selectOption(profileName);
    await expect(dialog.getByRole("combobox", { name: "Model" })).toBeDisabled();
    await expect(dialog.getByRole("combobox", { name: "Reasoning" })).toBeDisabled();
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");
    let stored = await getProviderCatalog(request);
    expect(stored.codex_profiles).toEqual([profileName]);
    expect(stored.global_default).toMatchObject({ provider: "codex", profile: profileName });

    await page.reload();
    dialog = await openSettings(page);
    await expect(dialog.getByRole("combobox", { name: "Codex profile" })).toHaveValue(profileName);
    await expect(dialog.getByRole("combobox", { name: "Model" })).toBeDisabled();

    await dialog.getByRole("button", { name: `Remove Codex profile ${profileName}` }).click();
    await expect(removeButtons()).toHaveCount(0);
    await expect(dialog.getByRole("combobox", { name: "Codex profile" })).toHaveValue("");
    await expect(dialog.getByRole("combobox", { name: "Model" })).toBeEnabled();
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");
    stored = await getProviderCatalog(request);
    expect(stored.codex_profiles).toEqual([]);
    expect(stored.global_default?.profile ?? null).toBeNull();
  });

  test("retains a model revert made during an in-flight save and commits it on the next save", { tag: "@case-settings-models-inflight-edit" }, async ({ page, request }) => {
    await openModule(page, names.module);
    const dialog = await openSettings(page);
    const model = dialog.getByRole("combobox", { name: "Model", exact: true });
    const initial = await model.inputValue();
    const reasoning = dialog.getByRole("combobox", { name: "Reasoning" });
    const initialReasoning = await reasoning.inputValue();
    const changed = "gpt-6.3-astra";
    expect(initial).not.toBe(changed);
    await model.selectOption(changed);
    await reasoning.selectOption("persistent");
    const pending = await holdGraphqlOperation(page, "UpdateProviderCatalog");
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await pending.held;
    // The default picker stays editable while provider activation is locked.
    await model.selectOption(initial);
    await reasoning.selectOption(initialReasoning);
    await pending.release();
    await expect(model).toHaveValue(initial);
    await expect(dialog.getByText(/^[1-9]\d* unsaved changes?$/)).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Save changes" })).toBeEnabled();
    expect((await getProviderCatalog(request)).global_default).toMatchObject({
      model: changed, reasoning: "persistent",
    });
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog.getByText("No unsaved changes", { exact: true })).toBeVisible();
    expect((await getProviderCatalog(request)).global_default?.model).toBe(initial);
    await page.reload();
    const reopened = await openSettings(page);
    await expect(reopened.getByRole("combobox", { name: "Model", exact: true })).toHaveValue(initial);
  });

  test("records pending Models changes in the ledger and commits them after a failed save is retried", { tag: "@case-settings-change-ledger" }, async ({
    page,
    request,
  }) => {
    await openModule(page, names.module);
    let dialog = await openSettings(page);
    const ledger = dialog.getByRole("log", { name: "Applied changes" });
    const entries = ledger.getByRole("listitem");
    await expect(ledger).toHaveText("No changes yet.");

    const gemini = dialog.getByRole("checkbox", { name: "Activate gemini" });
    const geminiWasActive = await gemini.isChecked();
    await gemini.setChecked(!geminiWasActive);
    const summary = `gemini activation changed from ${onOff(geminiWasActive)} to ${onOff(!geminiWasActive)}`;
    const entry = entries.filter({ hasText: summary });
    await expect(entry).toHaveAttribute("data-tone", "pending");
    await expect(entry.locator("time")).toHaveText("--:--");

    // Models stays mounted while hidden, so its draft survives rail navigation.
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await dialog.getByRole("tab", { name: "Models" }).click();
    await expect(gemini).toBeChecked({ checked: !geminiWasActive });
    await expect(dialog.getByText("1 unsaved change", { exact: true })).toBeVisible();
    await expect(entry).toHaveAttribute("data-tone", "pending");

    const release = await failGraphqlOperation(page, "UpdateProviderCatalog");
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog.getByRole("button", { name: "Save changes" })).toBeEnabled();
    await expect(dialog).not.toContainText("Model configuration saved.");
    await expect(dialog.getByText("1 unsaved change", { exact: true })).toBeVisible();
    await expect(gemini).toBeChecked({ checked: !geminiWasActive });
    await expect(entry).toHaveAttribute("data-tone", "pending");
    expect((await getProviderCatalog(request)).configurable_providers
      .find((row) => row.slug === "gemini")?.activated).toBe(geminiWasActive);

    await release();
    await dialog.getByRole("button", { name: "Save changes" }).click();
    await expect(dialog).toContainText("Model configuration saved.");
    await expect(dialog.getByText("No unsaved changes", { exact: true })).toBeVisible();
    await expect(entry).toHaveAttribute("data-tone", "applied");
    await expect(entry.locator("time")).toHaveText(/^\d{2}:\d{2}$/);

    // Only the three newest entries are shown.
    const claude = dialog.getByRole("checkbox", { name: "Activate claude" });
    await claude.setChecked(!(await claude.isChecked()));
    for (const profile of ["e2e-ledger-a", "e2e-ledger-b"]) {
      await dialog.getByRole("textbox", { name: "New Codex profile" }).fill(profile);
      await dialog.getByRole("button", { name: "Add", exact: true }).click();
    }
    await expect(ledger.locator('li[data-tone="pending"]')).toHaveCount(3);
    await expect(entries).toHaveCount(3);
    await expect(entry).toHaveCount(0);

    // Discard drops pending entries and leaves the applied one.
    await dialog.getByRole("button", { name: "Discard" }).click();
    await expect(entries).toHaveCount(1);
    await expect(entry).toHaveAttribute("data-tone", "applied");

    // The narrow modal layout hides the ledger.
    await page.setViewportSize({ width: 700, height: 800 });
    await expect(ledger).toBeHidden();
    await page.setViewportSize({ width: 1280, height: 720 });
    await expect(ledger).toBeVisible();

    // The ledger is modal-local: a remount starts empty while the save persists.
    await dialog.getByRole("button", { name: "Close dialog" }).click();
    dialog = await openSettings(page);
    await expect(dialog.getByRole("log", { name: "Applied changes" }))
      .toHaveText("No changes yet.");
    await page.reload();
    dialog = await openSettings(page);
    await expect(dialog.getByRole("checkbox", { name: "Activate gemini" }))
      .toBeChecked({ checked: !geminiWasActive });
    await expect(dialog.getByRole("log", { name: "Applied changes" }))
      .toHaveText("No changes yet.");
    expect((await getProviderCatalog(request)).configurable_providers
      .find((row) => row.slug === "gemini")?.activated).toBe(!geminiWasActive);
  });

  test("saves, discards, clears and reloads the conversation starter prompt", { tag: "@case-settings-conversation-prompt" }, async ({
    page,
    request,
  }) => {
    const savedPrompt = "Keep changes limited to the selected module.";
    const storedPrompt = async () => {
      const value = (await graphql(request, LoadInstantLaunchSettingDocument, {}))
        .instant_launch_setting?.value as { initial_prompt?: string } | null;
      return value?.initial_prompt ?? "";
    };
    const openConversations = async () => {
      const dialog = await openSettings(page);
      await dialog.getByRole("tab", { name: "Conversations" }).click();
      const prompt = dialog.getByRole("textbox", { name: "Conversation starter prompt" });
      await expect(prompt).toBeEnabled();
      return { dialog, prompt };
    };

    await openModule(page, names.module);
    let { dialog, prompt } = await openConversations();
    const save = dialog.getByRole("button", { name: "Save conversation settings" });
    const discard = dialog.getByRole("button", { name: "Discard" });
    await expect(prompt).toHaveValue("");
    await expect(dialog.getByText("0 / 8,000", { exact: true })).toBeVisible();
    await expect(save).toBeDisabled();
    await expect(discard).toBeDisabled();

    await prompt.fill("A draft to throw away");
    await discard.click();
    await expect(prompt).toHaveValue("");
    await expect(save).toBeDisabled();

    await prompt.fill(savedPrompt);
    await save.click();
    await expect(dialog).toContainText("Conversation settings saved.");
    await expect(save).toBeDisabled();
    await expect.poll(storedPrompt).toBe(savedPrompt);

    // The prompt is capped at 8,000 characters.
    await prompt.fill("x".repeat(8_001));
    await expect(dialog.getByText("8,000 / 8,000", { exact: true })).toBeVisible();
    expect((await prompt.inputValue()).length).toBe(8_000);

    // Closing is not a save: the unsaved draft is dropped.
    await prompt.fill("An unsaved draft");
    await dialog.getByRole("button", { name: "Close dialog" }).click();
    ({ dialog, prompt } = await openConversations());
    await expect(prompt).toHaveValue(savedPrompt);
    expect(await storedPrompt()).toBe(savedPrompt);

    // Remount through the shared Apollo read; leaving the tab is not a save.
    await prompt.fill("Draft abandoned on tab switch");
    await dialog.getByRole("tab", { name: "Models" }).click();
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    prompt = dialog.getByRole("textbox", { name: "Conversation starter prompt" });
    await expect(prompt).toHaveValue(savedPrompt);
    expect(await storedPrompt()).toBe(savedPrompt);

    await page.reload();
    ({ dialog, prompt } = await openConversations());
    await expect(prompt).toHaveValue(savedPrompt);

    await prompt.fill("");
    await dialog.getByRole("button", { name: "Save conversation settings" }).click();
    await expect(dialog).toContainText("Conversation settings saved.");
    await expect.poll(storedPrompt).toBe("");
    await page.reload();
    ({ dialog, prompt } = await openConversations());
    await expect(prompt).toHaveValue("");
  });

  test("reports a failed conversation settings read and keeps a failed save for retry", { tag: "@case-settings-conversation-failures" }, async ({
    page,
    request,
  }) => {
    const retried = "Prompt saved on the second attempt.";
    // The run host control can populate this shared query when the module opens.
    const releaseRead = await failGraphqlOperation(page, "LoadInstantLaunchSetting");
    await openModule(page, names.module);
    const dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await expect(dialog).toContainText("Conversation settings could not be loaded.");

    await releaseRead();
    // The panel mounts per visit, so returning to it reads again.
    await dialog.getByRole("tab", { name: "Models" }).click();
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    const prompt = dialog.getByRole("textbox", { name: "Conversation starter prompt" });
    await expect(prompt).toBeEnabled();
    await expect(dialog).not.toContainText("could not be loaded");

    await prompt.fill(retried);
    const releaseSave = await failGraphqlOperation(page, "UpdateInstantLaunchSetting");
    const save = dialog.getByRole("button", { name: "Save conversation settings" });
    await save.click();
    await expect(dialog).toContainText("Conversation settings could not be saved.");
    await expect(prompt).toHaveValue(retried);
    await expect(save).toBeEnabled();

    await releaseSave();
    await save.click();
    await expect(dialog).toContainText("Conversation settings saved.");
    const stored = (await graphql(request, LoadInstantLaunchSettingDocument, {}))
      .instant_launch_setting?.value as { initial_prompt?: string } | null;
    expect(stored?.initial_prompt).toBe(retried);
  });

  test("saves the default host, restores it after a failed save and keeps it after reload", { tag: "@case-settings-conversation-default-host" }, async ({
    page,
    request,
  }) => {
    const stored = async () => (await graphql(request, LoadInstantLaunchSettingDocument, {}))
      .instant_launch_setting?.value as { initial_prompt?: string; auto_close?: boolean; default_host?: string } | null;
    const before = await stored();
    const restore = { initialPrompt: before?.initial_prompt ?? "", autoClose: before?.auto_close ?? false };
    const openDefaultHost = async () => {
      const dialog = await openSettings(page);
      await dialog.getByRole("tab", { name: "Conversations" }).click();
      const hosts = dialog.getByRole("radiogroup", { name: "New agents start in" });
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toBeEnabled();
      return { dialog, hosts };
    };
    try {
      await openModule(page, names.module);
      let { dialog, hosts } = await openDefaultHost();
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      // The browser runs no chat host; Chat stays choosable with a note.
      await expect(dialog.getByText(/Chat host is not running\./)).toBeVisible();

      const releaseSave = await failGraphqlOperation(page, "UpdateInstantLaunchDefaultHost");
      await hosts.getByRole("radio", { name: "Chat" }).click();
      await expect(dialog.getByText(/The default host was not saved, so it is still Terminal\./)).toBeVisible();
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      await releaseSave();
      await dialog.getByRole("button", { name: "Retry", exact: true }).click();
      await expect(hosts.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
      await expect.poll(async () => (await stored())?.default_host).toBe("t3_thread");
      expect((await stored())?.initial_prompt ?? "").toBe(restore.initialPrompt);

      await page.reload();
      ({ dialog, hosts } = await openDefaultHost());
      await expect(hosts.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
      await hosts.getByRole("radio", { name: "Chat" }).focus();
      await page.keyboard.press("ArrowLeft");
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toBeFocused();
      await expect.poll(async () => (await stored())?.default_host).toBe("terminal");
    } finally {
      await graphql(request, UpdateInstantLaunchDefaultHostDocument, { ...restore, defaultHost: "terminal" });
    }
  });

  test("refreshes the open Default host control after a board preference lands", { tag: "@case-settings-board-preferences-refresh" }, async ({ page, request }) => {
    const update = (defaultHost: string) => graphql(request, UpdateInstantLaunchDefaultHostDocument, {
      initialPrompt: "", autoClose: false, defaultHost,
    });
    await installControlledStatusFeed(page);
    await update("terminal");
    await openModule(page, names.module);
    const dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    const hosts = dialog.getByRole("radiogroup", { name: "New agents start in" });
    await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
    await update("t3_thread");
    await emitControlledStatus(page, {
      event_kind: "board_preferences.changed", subject_kind: "board_preferences",
      subject_id: "launch-setting", work_item_id: null, payload: { keys: ["instant_launch"] },
    });
    await expect(hosts.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
  });

  test("edits the starter prompt from the Conversations section header", { tag: "@case-settings-conversation-header-entry" }, async ({
    page,
  }) => {
    const headerPrompt = "Prompt written from the Conversations header.";
    await openModule(page, names.module);
    await page.getByRole("button", { name: "Configure Conversations", exact: true }).click();
    const panel = page.getByRole("region", { name: "Conversation configuration" });
    await expect(panel).toBeVisible();
    const prompt = panel.getByRole("textbox", { name: "Conversation starter prompt" });
    await expect(prompt).toBeFocused();
    await prompt.fill(headerPrompt);
    await panel.getByRole("button", { name: "Save conversation settings" }).click();
    await expect(panel).toContainText("Conversation settings saved.");
    await panel.getByRole("button", { name: "Close Conversation configuration" }).click();
    await expect(panel).toHaveCount(0);

    // The same setting backs the Settings rail, and it is not a Models change.
    const dialog = await openSettings(page);
    await expect(dialog.getByRole("log", { name: "Applied changes" }))
      .toHaveText("No changes yet.");
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await expect(dialog.getByRole("textbox", { name: "Conversation starter prompt" }))
      .toHaveValue(headerPrompt);
  });

  test("reads an older setting as Terminal and saves a Default host choice alone across reloads", { tag: "@case-settings-default-host-save" }, async ({ page, request }) => {
    await chatHostCases.settingsDefaultHostSave(page, request, { moduleId: "", open: () => openModule(page, names.module) });
  });

  test("offers Retry for an unread Default host and keeps the old host when a save fails", { tag: "@case-settings-default-host-error" }, async ({ page, request }) => {
    await chatHostCases.settingsDefaultHostError(page, request, { moduleId: "", open: () => openModule(page, names.module) });
  });

  test("explains that chat devices need the desktop app and keeps the Default host note", { tag: "@case-settings-chat-host-install-absent" }, async ({ page }) => {
    await chatHostInstallCases.settingsChatHostInstallAbsent(page, { moduleId: "", open: () => openModule(page, names.module) });
    const devices = page.getByTestId("chat-server-block");
    await expect(devices).toHaveText(/Choosing a chat server needs the desktop app/);
    await expect(devices.getByRole("button", { name: /Connect|Disconnect|Make default/ })).toHaveCount(0);
  });
});
