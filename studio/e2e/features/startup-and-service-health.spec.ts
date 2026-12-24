import { expectBoardPeerNotices, mockBoardSharing } from "../board-sharing-support";
import { expect, test } from "@playwright/test";
import { resolve } from "node:path";
import { LoadResumePointDocument, UpdateResumePointDocument } from "../../src/features/settings/generated/resumePoint.documents";
import { ArchiveWorkTrackerWorkItemDocument } from "../../src/features/work-items/generated/workItems.documents";
import { featureSuite } from "./featureSuite";
import { ensureWorkflowFixture } from "../workflow-fixture";
import { createModule, createWorkItem, getModules, getWorkflowCatalog, getWorkItem, getWorkspace, graphql, openModule, selectModuleForProfile } from "../support";
import { mockChatHost } from "../chat-host-support";
import { chatHostInstallCases } from "../chat-host-install-support";

featureSuite("startup-and-service-health", () => {
  test("keeps peer notices separate from service health", { tag: "@case-startup-board-peer-health" }, async ({ page }) => {
    await mockBoardSharing(page, { enabled: true, localMacId: "home", readiness: { kind: "available", macs: [] }, peers: {} });
    await page.goto("/");
    await expect(page.getByRole("status", { name: "Board sync" })).toBeAttached();
    await expectBoardPeerNotices(page);
    await expect(page.getByText("One moment…", { exact: true })).toHaveCount(0);
  });

  test("starts without a chat host and reports it only where chats are chosen", { tag: "@case-startup-chat-host-failed-ready" }, async ({ page }) => {
    await mockChatHost(page, "off");
    await page.goto("/");
    // No chat host never gates startup: the workspace opens with no startup notice.
    const module = page.getByRole("tab", { name: "Onboarding Tour Module", exact: true });
    await module.click();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expect(page.getByText("One moment…", { exact: true })).toHaveCount(0);
    await expect(page.getByText(/chat host/i)).toHaveCount(0);
    // The chat surfaces say it: Settings > Conversations and the composer's Chat choice.
    await page.getByRole("button", { name: "Open Settings", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Studio settings", exact: true });
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await expect(dialog.getByText(/^Chat host is not running\. When a chat cannot start/)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await page.getByRole("radiogroup", { name: "Where the conversation runs" }).getByRole("radio", { name: "Chat", exact: true }).click();
    await expect(page.getByText("Chat host is not running", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await page.reload();
    await expect(module).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expect(page.getByText("Ticketry services could not start", { exact: true })).toHaveCount(0);
    await expect(page.getByText(/chat host/i)).toHaveCount(0);
  });

  test("never checks for or offers the chat host install at startup in the browser", { tag: "@case-startup-chat-host-install-absent" }, async ({ page }) => {
    await chatHostInstallCases.startupChatHostInstallAbsent(page, {
      moduleId: "",
      open: async () => {
        await page.goto("/");
        await page.getByRole("tab", { name: "Onboarding Tour Module", exact: true }).click();
      },
    });
  });

  test("recovers bootstrap after the local Rust adapter is initially unavailable", { tag: "@case-startup-bootstrap-retry" }, async ({ page }) => {
    await page.route("**/graphql", (route) => route.abort());
    await page.goto("/");
    await expect(page.getByText("The local server is not running.")).toBeVisible();
    const retry = page.getByRole("button", { name: "Retry", exact: true });
    await expect(retry).toBeVisible();
    await page.unroute("**/graphql");
    await retry.click();
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("tab", { name: "Onboarding Tour Module", exact: true })).toBeVisible();
    await page.reload();
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
  });

  test("automatically retries bootstrap after a network failure", { tag: "@case-startup-automatic-retry" }, async ({ page }) => {
    let unavailable = true;
    await page.route("**/graphql", (route) => unavailable ? route.abort() : route.continue());
    await page.goto("/");
    await expect(page.getByText("The local server is not running.")).toBeVisible();
    unavailable = false;
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible({ timeout: 15_000 });
    await page.reload();
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
  });

  test("keeps Settings reachable while connecting and returns to the gate on cancel", { tag: "@case-startup-connecting-settings" }, async ({ page }) => {
    let release!: () => void;
    const pending = new Promise<void>((resolve) => { release = resolve; });
    await page.route("**/graphql", async (route) => { await pending; await route.continue(); });
    try {
      await page.goto("/");
      await expect(page.getByText("One moment…", { exact: true })).toBeVisible();
      await expect(page.getByRole("tablist", { name: "Project module tabs" })).toHaveCount(0);
      await page.getByRole("button", { name: "Open Settings", exact: true }).click();
      await expect(page.getByRole("dialog", { name: "Studio settings", exact: true })).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog", { name: "Studio settings", exact: true })).toHaveCount(0);
      await expect(page.getByText("One moment…", { exact: true })).toBeVisible();
    } finally { release(); }
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
  });

  test("opens Settings from unavailable and provisioning gates without bypassing recovery", { tag: "@case-startup-error-settings" }, async ({ page }) => {
    let mode = "unavailable";
    await page.route("**/graphql", (route) => mode === "unavailable"
      ? route.abort()
      : route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Injected startup read failure" }] }) }));
    await page.goto("/");
    await expect(page.getByText("The local server is not running.")).toBeVisible();
    await page.getByRole("button", { name: "Open Settings", exact: true }).click();
    await expect(page.getByRole("dialog", { name: "Studio settings", exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toHaveCount(0);
    mode = "provisioning";
    await page.getByRole("button", { name: "Retry", exact: true }).click();
    await expect(page.getByText("The local work tracker is still starting up. Retrying…", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Open Settings", exact: true }).click();
    await expect(page.getByRole("dialog", { name: "Studio settings", exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await page.unroute("**/graphql");
    await page.getByRole("button", { name: "Retry", exact: true }).click();
    await expect(page.getByRole("tablist", { name: "Project module tabs" })).toBeVisible();
  });

  test("restores the linked module and selected Story after reload", { tag: "@case-startup-workspace-reload" }, async ({ page, request }) => {
    const project = await getWorkspace(request);
    const catalog = await ensureWorkflowFixture(request, project.id);
    const linkedModule = (await getModules(request, project.id))
      .find((row) => row.name === "Onboarding Tour Module")!;
    expect(linkedModule, "the onboarded linked module").toBeTruthy();
    const storyType = catalog.issue_types.nodes.find((row) => row.name === "Story")!;
    const story = await createWorkItem(request, project.id, {
      name: "Startup restoration Story", parent_id: linkedModule.id, issue_type_id: storyType.id,
    });
    expect(await getWorkItem(request, story.id)).toMatchObject({
      name: story.name, parent_id: linkedModule.id, issue_type_id: storyType.id,
    });
    await page.goto("/");
    const module = page.getByRole("tab", { name: "Onboarding Tour Module", exact: true });
    await module.click();
    await page.getByRole("treeitem", { name: new RegExp(story.name) }).click();
    await expect(page.getByTestId("issue-name")).toContainText(story.name);
    await page.reload();
    await expect(module).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("issue-name")).toContainText(story.name);
    expect(await getWorkItem(request, story.id)).toMatchObject({
      name: story.name, parent_id: linkedModule.id, issue_type_id: storyType.id,
    });
    await expect(page.getByRole("form", { name: "Create module", exact: true })).toHaveCount(0);
  });

  test("restores a remembered scratch workspace without starting a conversation", { tag: "@case-startup-scratch-reload" }, async ({ page, request }) => {
    const project = await getWorkspace(request);
    const linked = (await getModules(request, project.id)).find((row) => row.name === "Onboarding Tour Module")!;
    // A shared Story selection wins over local scratch. Start with a Resume
    // point for this module that has no Story selected, independent of test order.
    await graphql(request, UpdateResumePointDocument, {
      value: { projectId: project.id, moduleId: linked.id, selectedTicketByModule: {}, activeTabByTicket: {} },
    });
    await page.goto("/");
    const module = page.getByRole("tab", { name: linked.name, exact: true });
    await expect(module).toHaveAttribute("aria-selected", "true");
    await page.evaluate((id) => localStorage.setItem("studio.selectedTaskByModule:v1", JSON.stringify({ [id]: "__scratch__" })), linked.id);
    await page.reload();
    await expect(module).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("treeitem", { name: /New conversation/ })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("issue-name")).toHaveCount(0);
    await page.reload();
    await expect(page.getByRole("treeitem", { name: /New conversation/ })).toHaveAttribute("aria-selected", "true");
  });

  test("keeps an all-hidden workspace empty through startup and restores its tab from the picker", { tag: "@case-startup-hidden-module" }, async ({ page }) => {
    await page.goto("/");
    const module = page.getByRole("tab", { name: "Onboarding Tour Module", exact: true });
    await module.click();
    await page.getByRole("button", { name: "Hide Onboarding Tour Module tab", exact: true }).click();
    await expect(module).toHaveCount(0);
    await page.reload();
    await expect(page.getByTestId("empty-module-workspace")).toBeVisible();
    await expect(page.getByRole("tablist", { name: "Project module tabs" }).getByRole("tab", { selected: true })).toHaveCount(0);
    await expect(page.getByRole("dialog", { name: /folder/i })).toHaveCount(0);
    await page.getByRole("button", { name: "Open module picker", exact: true }).click();
    const picker = page.getByRole("dialog", { name: "Module picker", exact: true });
    const search = picker.getByRole("combobox", { name: "Search modules" });
    await search.fill("Onboarding Tour Module");
    await search.press("ArrowDown");
    await search.press("Enter");
    await expect(module).toHaveAttribute("aria-selected", "true");
    await page.reload();
    await expect(module).toHaveAttribute("aria-selected", "true");
  });

  test("leaves a removed remembered module unselected without prompting for a folder", { tag: "@case-startup-missing-module" }, async ({ page, request }) => {
    const project = await getWorkspace(request);
    const catalog = await getWorkflowCatalog(request, project.id);
    const moduleType = catalog.issue_types.nodes.find((type) => type.level === "module" && type.name === "Module");
    expect(moduleType, "the onboarded Module type").toBeTruthy();
    const remembered = await createModule(request, project.id, {
      name: "Startup Archived Module", issue_type_id: moduleType!.id,
    });
    await selectModuleForProfile(request, project.id, remembered.id, resolve(".."));
    await openModule(page, remembered.name);

    const loadResumePoint = async () => (await graphql(request, LoadResumePointDocument, {})).resume_point_setting;
    await expect.poll(loadResumePoint).toMatchObject({ value: { projectId: project.id, moduleId: remembered.id } });
    // Archive with Studio closed so the old navigation still points to this module.
    await page.goto("about:blank");
    const archived = await graphql(request, ArchiveWorkTrackerWorkItemDocument, { id: remembered.id, isArchived: true });
    expect(archived.update_work_item.is_archived).toBe(true);
    expect((await getModules(request, project.id)).map(({ id }) => id)).not.toContain(remembered.id);
    expect(await loadResumePoint()).toMatchObject({ value: { moduleId: remembered.id } });

    await page.goto("/");
    const tabs = page.getByRole("tablist", { name: "Project module tabs" });
    await expect(tabs.getByRole("tab", { name: "Onboarding Tour Module", exact: true })).toHaveAttribute("aria-selected", "false");
    await expect(tabs.getByRole("tab", { name: remembered.name, exact: true })).toHaveCount(0);
    await expect(tabs.getByRole("tab", { selected: true })).toHaveCount(0);
    // SprintModuleRecovery names its region by the compiled edition; read that
    // edition from the adapter and require the frontend marker to agree.
    const runtimeConfiguration = await page.request.get("/runtime-configuration");
    expect(runtimeConfiguration.ok()).toBe(true);
    const { edition } = await runtimeConfiguration.json() as { edition: string };
    await expect(page.locator("html")).toHaveAttribute("data-ticketry-edition", edition);
    const recoveryLabels: Record<string, string> = { core: "Sprint module recovery", pocock: "Module selection" };
    expect(Object.keys(recoveryLabels)).toContain(edition);
    await expect(page.getByRole("region", { name: recoveryLabels[edition], exact: true })).toContainText("Select a module to view its stories.");
    await expect(page.getByRole("form", { name: "Create module", exact: true })).toHaveCount(0);
    await expect(page.getByRole("dialog", { name: /folder/i })).toHaveCount(0);
  });
});
