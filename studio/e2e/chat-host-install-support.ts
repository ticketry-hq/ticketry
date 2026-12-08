import { expect, type Locator, type Page } from "@playwright/test";
import { hostedRow, mockChatHost, mockInstantRunTickets, type ChatHostContext } from "./chat-host-support";
import { openSettings } from "./settings-support";

/**
 * Chat host install (Phase 5) browser cases. The pinned T3 is downloaded and
 * installed only by the desktop app: the browser runtime has no install member,
 * so no install UI may appear and today's Off copy stands. The install states
 * themselves are covered by component tests with a fake runtime and by
 * overhaul cases 931 to 935 (`src/test/overhaulChatHostInstallAcceptance.test.tsx`).
 */

const INSTALL_TEST_IDS = [
  "chat-host-install-panel",
  "chat-host-install-note",
  "chat-host-install-progress",
  "chat-host-install-action",
  "chat-host-line",
];
const INSTALL_TEXT = /Download chat host|Install from a file|Chat host installed|Chat host is not installed|Reinstall|Checking the chat host/;

/** No install panel, note, bar, button or install sentence inside `scope`. */
export async function expectNoInstallUi(scope: Page | Locator): Promise<void> {
  for (const id of INSTALL_TEST_IDS) await expect(scope.getByTestId(id)).toHaveCount(0);
  await expect(scope.getByText(INSTALL_TEXT)).toHaveCount(0);
  await expect(scope.getByRole("progressbar", { name: "Chat host install progress" })).toHaveCount(0);
}

const LIVE = "chat-e2e-install-live";

function composer(page: Page) {
  return {
    open: () => page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click(),
    input: page.getByRole("textbox", { name: "First message for the new conversation" }),
    hosts: page.getByRole("radiogroup", { name: "Where the conversation runs" }),
  };
}

export const chatHostInstallCases = {
  /** A hosted chat's browser body keeps its desktop-app note and shows no install state. */
  async agentChatHostInstall(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await mockInstantRunTickets(page, [hostedRow(LIVE, "Install-free chat")], { moduleId: context.moduleId });
    await context.open();
    await page.locator(`[data-task-id="__instant_run__:${LIVE}"]`).click();
    const state = page.getByTestId("agent-chat-state");
    await expect(state).toHaveAttribute("data-state", "browser-hosted");
    await expect(state).toHaveText("Hosted chats open in the desktop app.");
    await expectNoInstallUi(page);
  },

  /** Settings > Conversations keeps Default host and today's note, with no Chat host panel. */
  async settingsChatHostInstallAbsent(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await context.open();
    const dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await expect(dialog.getByRole("radiogroup", { name: "New agents start in" })).toBeVisible();
    await expect(dialog.getByText(/^Chat host is not running\. When a chat cannot start/)).toBeVisible();
    await expect(dialog.getByRole("heading", { name: "Chat host", exact: true })).toHaveCount(0);
    await expectNoInstallUi(dialog);
  },

  /** The composer's Chat note stays "Chat host is not running", never an install note. */
  async conversationComposerInstallAbsent(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await context.open();
    const { open, hosts, input } = composer(page);
    await open();
    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await expect(page.getByText("Chat host is not running", { exact: true })).toBeVisible();
    await expectNoInstallUi(page);
    await input.press("Escape");
    await expect(input).toHaveCount(0);
  },

  /** Startup never checks or offers the chat host install: no gate, notice or prompt. */
  async startupChatHostInstallAbsent(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await context.open();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expectNoInstallUi(page);
    await page.reload();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expectNoInstallUi(page);
  },

  /** A refused Chat launch keeps its refusal and Start in a terminal instead, with no download offer. */
  async agentLaunchChatInstallAbsent(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await context.open();
    const { open, hosts, input } = composer(page);
    await open();
    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await input.fill("Install-free chat prompt");
    await input.press("Meta+Enter");
    const refusal = page.getByRole("alert").filter({ hasText: "Chat host is not running" });
    await expect(refusal).toBeFocused();
    await expect(refusal.getByRole("button", { name: "Start in a terminal instead" })).toBeVisible();
    await expectNoInstallUi(page);
    await input.press("Escape");
    await expect(input).toHaveCount(0);
  },
};
