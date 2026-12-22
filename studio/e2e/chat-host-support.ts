import { expect, type APIRequestContext, type Page, type Route } from "@playwright/test";
import { graphql } from "./support";
import { LoadInstantLaunchSettingDocument, UpdateInstantLaunchDefaultHostDocument } from "../src/features/settings/generated/instantLaunch.documents";
import { failGraphqlOperation } from "./graphql-failure-injection";
import { openSettings } from "./settings-support";

/**
 * Chat-host browser cases. No T3 sidecar runs in the e2e stack and browser
 * development never runs a chat host: `browserAgentChat` always reports Off.
 * Hosted chats are therefore added to a module's real `InstantRunTickets`
 * answer at the network boundary; every other request reaches the adapter.
 */

/** One chat-hosted `InstantRunTickets` row, in the wire's own field names. */
export interface HostedRow {
  agent_run_id: string;
  title: string;
  user_title: string | null;
  started_at: string;
  host: "t3_thread";
  t3_thread_id: string;
  ended_at: string | null;
  end_kind: string | null;
  outside_activity_at: string | null;
  closed_at: string | null;
  closed_by: string | null;
}

/** A live hosted row unless `endedAt` is given; `endKind` defaults to terminated once ended. */
export function hostedRow(
  agentRunId: string,
  title: string,
  options: {
    endedAt?: string | null;
    endKind?: string | null;
    outsideActivityAt?: string | null;
    closedAt?: string | null;
    closedBy?: "person" | "t3" | null;
  } = {},
): HostedRow {
  const endedAt = options.endedAt ?? null;
  return {
    agent_run_id: agentRunId,
    title,
    user_title: null,
    started_at: "2026-12-08T09:00:00Z",
    host: "t3_thread",
    t3_thread_id: `thread-${agentRunId}`,
    ended_at: endedAt,
    end_kind: endedAt ? options.endKind ?? "terminated" : null,
    outside_activity_at: options.outsideActivityAt ?? null,
    closed_at: options.closedAt ?? null,
    closed_by: options.closedBy ?? (options.closedAt ? "person" : null),
  };
}

/**
 * The only status the browser can show. Desktop states (starting, failed,
 * unreachable, version mismatch) come from the native runtime and are
 * covered by unit tests and the desktop harness. The development endpoint
 * answers 404, so no development thread map is mixed in.
 */
export async function mockChatHost(page: Page, status: "off"): Promise<void> {
  expect(status, "browser development always reports the chat host Off").toBe("off");
  await page.route("**/agent-chat-dev", (route) => route.fulfill({ status: 404, body: "" }));
}

/**
 * Adds `rows` to the module's real ticket list, live rows first and ended
 * rows after the real ones, as the server orders them. Opening a marked chat
 * sends `AcknowledgeChatOutsideActivity`, answered here: it clears the mark
 * on the row, unless `refuseAcknowledgements` is above zero.
 */
export async function mockInstantRunTickets(page: Page, rows: HostedRow[], options: { moduleId: string }) {
  const control = { acknowledged: [] as string[], refuseAcknowledgements: 0 };
  const handler = async (route: Route) => {
    const body = route.request().postDataJSON();
    if (body?.operationName === "AcknowledgeChatOutsideActivity") {
      control.acknowledged.push(body.variables.id);
      if (control.refuseAcknowledgements > 0) {
        control.refuseAcknowledgements -= 1;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture acknowledgement refused" }] }) });
        return;
      }
      const row = rows.find((candidate) => candidate.agent_run_id === body.variables.id);
      if (row) row.outside_activity_at = null;
      await route.fulfill({ contentType: "application/json", body: JSON.stringify({ data: { update_agent_run: { __typename: "AgentRuns", id: body.variables.id, status: "terminated" } } }) });
      return;
    }
    if (body?.operationName !== "InstantRunTickets" || body.variables?.moduleId !== options.moduleId) {
      await route.fallback();
      return;
    }
    const response = await route.fetch();
    const envelope = await response.json();
    envelope.data.tickets = [
      ...rows.filter((row) => !row.ended_at),
      ...envelope.data.tickets,
      ...rows.filter((row) => row.ended_at && !row.closed_at),
      ...rows.filter((row) => row.closed_at).sort((a, b) =>
        (b.closed_at ?? "").localeCompare(a.closed_at ?? "")
      ),
    ];
    await route.fulfill({ response, json: envelope });
  };
  await page.route("**/graphql", handler);
  return control;
}

async function storedDefaultHost(request: APIRequestContext) {
  return ((await graphql(request, LoadInstantLaunchSettingDocument, {})).instant_launch_setting?.value as
    { default_host?: string; initial_prompt?: string; auto_close?: boolean } | null);
}

/** Saves `host` with the stored prompt and auto-close, as the Settings control does. */
async function saveDefaultHost(request: APIRequestContext, host: "terminal" | "t3_thread") {
  const stored = await storedDefaultHost(request);
  await graphql(request, UpdateInstantLaunchDefaultHostDocument, {
    initialPrompt: stored?.initial_prompt ?? "", autoClose: stored?.auto_close ?? false, defaultHost: host,
  });
}

/** Runs `body` with the saved Default host set, then restores Terminal. */
export async function withDefaultHost(request: APIRequestContext, host: "terminal" | "t3_thread", body: () => Promise<void>) {
  await saveDefaultHost(request, host);
  try {
    await body();
  } finally {
    await saveDefaultHost(request, "terminal");
  }
}

function row(page: Page, runId: string) {
  return page.locator(`[data-task-id="__instant_run__:${runId}"]`);
}

function workspaceTabs(page: Page) {
  return page.getByRole("tablist", { name: "Workspace tabs" });
}

function savedTarget(page: Page, moduleId: string) {
  return page.evaluate((key) =>
    JSON.parse(localStorage.getItem("studio.activeWorkspaceByBucket:v2") ?? "{}")[key] ?? null, `__scratch__:${moduleId}`);
}

function composer(page: Page) {
  return {
    input: page.getByRole("textbox", { name: "First message for the new conversation" }),
    hosts: page.getByRole("radiogroup", { name: "Where the conversation runs" }),
    start: page.getByRole("button", { name: "Start", exact: true }),
    refusal: page.getByRole("alert").filter({ hasText: "Chat host is not running" }),
  };
}

/** Collects every GraphQL operation the page sends, by name. */
function recordOperations(page: Page) {
  const sent: { name: string; variables: string }[] = [];
  page.on("request", (request) => {
    if (!request.url().endsWith("/graphql")) return;
    const body = request.postDataJSON();
    if (body?.operationName) sent.push({ name: body.operationName, variables: JSON.stringify(body.variables ?? {}) });
  });
  return sent;
}

/** What the browser cases need about the module under test. */
export interface ChatHostContext {
  readonly moduleId: string;
  /** Opens the module from a fresh page load. */
  readonly open: () => Promise<void>;
}

/** Waits for the terminal launch `action` sends and returns its run id and variables. */
export async function observeTerminalLaunch(page: Page, action: () => Promise<unknown>) {
  const response = page.waitForResponse((sent) => sent.url().endsWith("/graphql") && sent.request().postDataJSON()?.operationName === "CreateTerminalSession");
  await action();
  const completed = await response;
  const envelope = await completed.json();
  expect(envelope.errors, JSON.stringify(envelope)).toBeUndefined();
  return { runId: envelope.data.terminal_session.agent_run_id as string, variables: completed.request().postDataJSON().variables as Record<string, unknown> };
}

const LIVE = "chat-e2e-host-live";
const ENDED = "chat-e2e-host-ended";

export const chatHostCases = {
  /** A hosted chat opens alone in the browser (desktop app note) and restores; a Chat launch is refused and a terminal starts instead. */
  async agentChatHostedRun(page: Page, context: ChatHostContext) {
    await context.open();
    await expect(row(page, LIVE)).toHaveCount(0);
    await expect(page.getByRole("tab", { name: /^Chat for / })).toHaveCount(0);
    await mockChatHost(page, "off");
    await mockInstantRunTickets(page, [hostedRow(LIVE, "Live hosted run")], { moduleId: context.moduleId });
    await context.open();
    const tabs = workspaceTabs(page);
    await row(page, LIVE).click();
    await expect(tabs.getByRole("tab", { name: "Chat for Live hosted run" })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "browser-hosted");
    await expect(page.getByTestId("agent-chat-state")).toHaveText("Hosted chats open in the desktop app.");
    await page.reload();
    await expect(row(page, LIVE)).toHaveAttribute("aria-selected", "true");
    await expect(tabs.getByRole("tab", { name: "Chat for Live hosted run" })).toHaveAttribute("aria-selected", "true");

    const { input, hosts, start, refusal } = composer(page);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await input.fill("Hosted run prompt");
    await start.click();
    await expect(refusal).toBeFocused();
    const terminal = await observeTerminalLaunch(page, () => refusal.getByRole("button", { name: "Start in a terminal instead" }).click());
    expect(terminal.variables).toMatchObject({ kind: "instant", prompt: "Hosted run prompt" });
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
    return terminal.runId;
  },

  /** The browser's chat host is Off from the start and stays Off: never Checking, unknown or Unreachable. */
  async agentChatHostUnreachable(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await mockInstantRunTickets(page, [hostedRow(LIVE, "Off host chat")], { moduleId: context.moduleId });
    await context.open();
    await row(page, LIVE).click();
    const body = page.getByTestId("agent-chat-body");
    await expect(page.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "browser-hosted");
    // Past CHAT_HOST_CHECK_TIMEOUT_MS (5 s): an unknown status would turn into
    // "Chat host status unknown" with Check again by now.
    await page.waitForTimeout(5_500);
    await expect(page.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "browser-hosted");
    for (const text of ["Chat host is not responding", "Chat host status unknown", "Checking the chat host", "Starting the chat host"]) {
      await expect(body.getByText(text)).toHaveCount(0);
    }
    await expect(body.getByRole("button")).toHaveCount(0);
    // A known, not-Ready status: the composer says so as soon as Chat is chosen.
    const { hosts } = composer(page);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await expect(page.getByText("Chat host is not running", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    const dialog = await openSettings(page);
    await dialog.getByRole("tab", { name: "Conversations" }).click();
    await expect(dialog.getByText(/^Chat host is not running\. When a chat cannot start/)).toBeVisible();
  },

  /** A listed hosted chat opens as its own tab, holds no terminal session and saves `{kind: "chat"}`. */
  async workspaceChatTabNoSession(page: Page, context: ChatHostContext) {
    await context.open();
    await expect(page.getByRole("tab", { name: /^Chat for / })).toHaveCount(0);
    await mockChatHost(page, "off");
    await mockInstantRunTickets(page, [hostedRow(LIVE, "Live tab chat"), hostedRow(ENDED, "Ended tab chat", { endedAt: new Date().toISOString() })], { moduleId: context.moduleId });
    const sent = recordOperations(page);
    await context.open();
    const tabs = workspaceTabs(page);
    await row(page, LIVE).click();
    await expect(row(page, LIVE)).toHaveAttribute("aria-selected", "true");
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(tabs.getByRole("tab", { name: "Chat for Live tab chat" })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("agent-chat-body")).toHaveAttribute("data-run-id", LIVE);
    // The one terminal host stays mounted for the workspace, hidden behind the chat.
    await expect(page.getByTestId("terminal-host-wrapper")).toBeHidden();
    await expect(page.locator(`[data-terminal-run-id="${LIVE}"]`)).toHaveCount(0);
    // A hosted chat tab offers Close; closing it is @case-agent-chat-close.
    await expect(tabs.getByRole("button", { name: "Close chat for Live tab chat" })).toBeVisible();
    expect(await savedTarget(page, context.moduleId)).toEqual({ kind: "chat", agentRunId: LIVE });
    // The keyboard reaches the ended chat's tab from the row list; Enter opens it.
    for (let step = 0; step < 8 && await row(page, ENDED).getAttribute("aria-selected") !== "true"; step += 1) {
      await page.keyboard.press("ArrowDown");
    }
    await expect(row(page, ENDED)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(tabs.getByRole("tab", { name: "Chat for Ended tab chat" })).toHaveAttribute("title", /\(ended\)$/);
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    // Nothing asked the server for a terminal session of either chat run.
    const chatRequests = sent.filter((operation) => operation.name !== "InstantRunTickets"
      && (operation.variables.includes(LIVE) || operation.variables.includes(ENDED)));
    expect(chatRequests).toEqual([]);
  },

  /** A saved v2 chat target restores as the chat; an unlisted one lands on Details and is resaved. */
  async workspaceChatTabRestore(page: Page, context: ChatHostContext) {
    await mockChatHost(page, "off");
    await mockInstantRunTickets(page, [hostedRow(LIVE, "Restored tab chat")], { moduleId: context.moduleId });
    await context.open();
    const tabs = workspaceTabs(page);
    await row(page, LIVE).click();
    await expect(tabs.getByRole("tab", { name: "Chat for Restored tab chat" })).toHaveAttribute("aria-selected", "true");
    await expect.poll(() => savedTarget(page, context.moduleId)).toEqual({ kind: "chat", agentRunId: LIVE });

    await page.reload();
    await expect(row(page, LIVE)).toHaveAttribute("aria-selected", "true");
    await expect(tabs.getByRole("tab", { name: "Chat for Restored tab chat" })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "browser-hosted");

    await page.evaluate((key) => {
      const stored = JSON.parse(localStorage.getItem("studio.activeWorkspaceByBucket:v2") ?? "{}");
      stored[key] = { kind: "chat", agentRunId: "chat-e2e-host-gone" };
      localStorage.setItem("studio.activeWorkspaceByBucket:v2", JSON.stringify(stored));
    }, `__scratch__:${context.moduleId}`);
    await page.reload();
    await expect(page.getByRole("treeitem", { name: /^New conversation/ })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("tab", { name: /^Chat for / })).toHaveCount(0);
    await expect.poll(() => savedTarget(page, context.moduleId)).toEqual({ kind: "details" });
  },

  /** A saved Chat default is named by Default, refused in the browser, and a one-launch Terminal choice starts a terminal. */
  async agentLaunchChatDefault(page: Page, request: APIRequestContext, context: ChatHostContext) {
    let launched = "";
    await withDefaultHost(request, "t3_thread", async () => {
      await context.open();
      const { input, hosts, start, refusal } = composer(page);
      await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
      await expect(hosts.getByRole("radio", { name: "Default (Chat)" })).toHaveAttribute("aria-checked", "true");
      await expect(page.getByText("Chat host is not running", { exact: true })).toBeVisible();
      await input.fill("Default host prompt");
      await start.click();
      await expect(refusal).toBeFocused();
      await expect(input).toHaveValue("Default host prompt");
      // Choosing a host clears the refusal; Terminal applies to this launch only.
      await hosts.getByRole("radio", { name: "Terminal", exact: true }).click();
      await expect(refusal).toHaveCount(0);
      const terminal = await observeTerminalLaunch(page, () => start.click());
      expect(terminal.variables).toMatchObject({ kind: "instant", prompt: "Default host prompt" });
      launched = terminal.runId;
      await expect(input).toHaveCount(0);
      await page.getByRole("button", { name: "Open Settings" }).focus();
      await page.keyboard.press("Meta+Shift+i");
      await expect(hosts.getByRole("radio", { name: "Default (Chat)" })).toHaveAttribute("aria-checked", "true");
      await page.keyboard.press("Escape");
      expect((await storedDefaultHost(request))?.default_host).toBe("t3_thread");
    });
    return launched;
  },

  /** An explicit Chat is refused with the reason and a terminal offer that keeps the prompt and agent; Escape keeps no host. */
  async agentLaunchChatRefused(page: Page, context: ChatHostContext) {
    await context.open();
    const sent = recordOperations(page);
    const { input, hosts, refusal } = composer(page);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await page.keyboard.press("Escape");
    await expect(input).toHaveCount(0);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await expect(hosts.getByRole("radio", { name: "Default (Terminal)" })).toHaveAttribute("aria-checked", "true");

    await hosts.getByRole("radio", { name: "Chat", exact: true }).click();
    await page.getByRole("combobox", { name: "Agent for the new conversation" }).selectOption("codex");
    await input.fill("Refused chat prompt");
    await input.press("Meta+Enter");
    await expect(refusal).toBeFocused();
    await expect(refusal.getByRole("button", { name: "Start in a terminal instead" })).toBeVisible();
    expect(sent.filter((operation) => operation.name === "CreateAgentRun" || operation.name === "CreateTerminalSession")).toEqual([]);
    const terminal = await observeTerminalLaunch(page, () => refusal.getByRole("button", { name: "Start in a terminal instead" }).click());
    expect(terminal.variables).toMatchObject({ kind: "instant", prompt: "Refused chat prompt", provider: "codex" });
    await expect(input).toHaveCount(0);
    expect(sent.filter((operation) => operation.name === "CreateAgentRun")).toEqual([]);
    return terminal.runId;
  },

  /** With a Chat default, a no-prompt entry opens the composer on Chat; an empty prompt cannot start. */
  async agentLaunchChatNoPrompt(page: Page, request: APIRequestContext, context: ChatHostContext) {
    await withDefaultHost(request, "t3_thread", async () => {
      await context.open();
      const sent = recordOperations(page);
      const { input, hosts, start } = composer(page);
      await page.getByRole("button", { name: "Open Settings" }).focus();
      await page.keyboard.press("Meta+i");
      await expect(input).toBeFocused();
      await expect(hosts.getByRole("radio", { name: "Chat", exact: true })).toHaveAttribute("aria-checked", "true");
      await expect(start).toBeDisabled();
      await expect(start).toHaveAttribute("title", "Type a message to start");
      await input.fill("   ");
      await expect(start).toBeDisabled();
      await page.keyboard.press("Escape");
      await expect(input).toHaveCount(0);
      await page.getByRole("treeitem", { name: /^New conversation/ }).click();
      await expect(hosts.getByRole("radio", { name: "Chat", exact: true })).toHaveAttribute("aria-checked", "true");
      await page.keyboard.press("Escape");
      expect(sent.filter((operation) => operation.name === "CreateAgentRun" || operation.name === "CreateTerminalSession")).toEqual([]);
    });
  },

  /** An older setting without a host reads Terminal; a choice saves the host alone and survives reload. */
  async settingsDefaultHostSave(page: Page, request: APIRequestContext, context: ChatHostContext) {
    const before = await storedDefaultHost(request);
    const openDefaultHost = async () => {
      const dialog = await openSettings(page);
      await dialog.getByRole("tab", { name: "Conversations" }).click();
      const hosts = dialog.getByRole("radiogroup", { name: "New agents start in" });
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toBeEnabled();
      return hosts;
    };
    try {
      await saveDefaultHost(request, "t3_thread");
      // A row saved before the host existed has no default_host: it reads Terminal.
      const older = async (route: Route) => {
        if (route.request().postDataJSON()?.operationName !== "LoadInstantLaunchSetting") return route.fallback();
        const response = await route.fetch();
        const envelope = await response.json();
        const value = envelope.data.instant_launch_setting?.value;
        if (value) delete value.default_host;
        await route.fulfill({ response, json: envelope });
      };
      await page.route("**/graphql", older);
      await context.open();
      let hosts = await openDefaultHost();
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      await page.unroute("**/graphql", older);

      await page.reload();
      hosts = await openDefaultHost();
      await expect(hosts.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
      await hosts.getByRole("radio", { name: "Terminal" }).click();
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      await expect.poll(async () => (await storedDefaultHost(request))?.default_host).toBe("terminal");
      expect((await storedDefaultHost(request))?.initial_prompt ?? "").toBe(before?.initial_prompt ?? "");
      await page.reload();
      hosts = await openDefaultHost();
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
    } finally {
      await saveDefaultHost(request, "terminal");
    }
  },

  /** A failed read offers Retry and nothing saveable; a failed save keeps the old host with Retry. */
  async settingsDefaultHostError(page: Page, request: APIRequestContext, context: ChatHostContext) {
    try {
      await context.open();
      const releaseRead = await failGraphqlOperation(page, "LoadInstantLaunchSetting");
      const dialog = await openSettings(page);
      await dialog.getByRole("tab", { name: "Conversations" }).click();
      const section = dialog.getByRole("region", { name: "New agents start in" });
      await expect(section).toContainText("The default host could not be loaded.");
      await expect(section.getByRole("radiogroup", { name: "New agents start in" })).toHaveCount(0);
      await releaseRead();
      await section.getByRole("button", { name: "Retry", exact: true }).click();
      const hosts = section.getByRole("radiogroup", { name: "New agents start in" });
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      // The re-read must settle first: a busy group takes no input.
      await expect(section).toHaveAttribute("aria-busy", "false");

      const releaseSave = await failGraphqlOperation(page, "UpdateInstantLaunchDefaultHost");
      await hosts.getByRole("radio", { name: "Terminal" }).focus();
      await page.keyboard.press("ArrowRight");
      await expect(section).toContainText("The default host was not saved, so it is still Terminal.");
      await expect(hosts.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
      expect((await storedDefaultHost(request))?.default_host ?? "terminal").toBe("terminal");
      await releaseSave();
      await section.getByRole("button", { name: "Retry", exact: true }).click();
      await expect(hosts.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
      await expect(section).not.toContainText("was not saved");
      await expect.poll(async () => (await storedDefaultHost(request))?.default_host).toBe("t3_thread");
    } finally {
      await saveDefaultHost(request, "terminal");
    }
  },
};
