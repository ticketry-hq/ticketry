import { afterEach, describe, expect, it, vi } from "vitest";

const toast = vi.hoisted(() => ({ error: vi.fn(), success: vi.fn(), warning: vi.fn() }));
const settings = vi.hoisted(() => ({ defaultHost: undefined as string | undefined }));
vi.mock("../../../state/clientStore", () => ({ toast }));
vi.mock("../../settings/instant/instantLaunchSettingQuery", () => ({
  cachedInstantLaunchSettings: () =>
    settings.defaultHost === undefined ? undefined : { defaultHost: settings.defaultHost },
}));
vi.mock("./liveChatIncumbent", () => ({ liveChatRunOn: () => null }));
const host = vi.hoisted(() => ({ desktop: true, chatBuild: true, state: "ready", attached: false }));
vi.mock("@tauri-apps/api/core", async (actual) => ({
  ...(await actual<object>()),
  isTauri: () => host.desktop,
}));
vi.mock("../../agent-chat", () => ({
  chatAvailable: () => host.chatBuild,
  currentChatHostStatus: () => ({ state: host.state }),
  attachedLaunchNow: () => host.attached,
  T3_CODE_NOT_RUNNING: "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.",
}));

const { toastLaunchRefusal } = await import("./chatRefusalToast");

const handlers = () => ({ retry: vi.fn(), runInTerminal: vi.fn() });
const lastToast = () => toast.error.mock.calls.at(-1) as [string, { label: string }[] | undefined];

describe("the launch refusal toast for a host's start failure (S6 review #7)", () => {
  afterEach(() => {
    vi.clearAllMocks();
    settings.defaultHost = undefined;
    Object.assign(host, { desktop: true, chatBuild: true, state: "ready", attached: false });
  });

  it("reads in words, not the raw code, and offers nothing on a terminal run", () => {
    toastLaunchRefusal("Agent run could not be started", "terminal_runtime_start_failed", "item-1", handlers(), {
      host: "terminal",
    });
    const [message, actions] = lastToast();
    expect(message).toMatch(/^Agent run could not be started: /);
    expect(message).not.toContain("terminal_runtime_start_failed");
    expect(actions ?? []).toEqual([]);
  });

  it("offers Run in terminal when the person chose Chat", () => {
    const ways = handlers();
    toastLaunchRefusal("Agent run could not be started", "terminal_runtime_start_failed", "item-1", ways, {
      host: "t3_thread",
    });
    const [message, actions] = lastToast();
    expect(message).not.toContain("terminal_runtime_start_failed");
    expect(actions?.map((action) => action.label)).toEqual(["Run in terminal"]);
  });

  it("offers Run in terminal when no host was chosen and the default is Chat", () => {
    settings.defaultHost = "t3_thread";
    toastLaunchRefusal("Agent run could not be started", "terminal_runtime_start_failed", "item-1", handlers());
    expect(lastToast()[1]?.map((action) => action.label)).toEqual(["Run in terminal"]);
  });

  it.each([
    ["the chat host is Off", { state: "off" }],
    ["the build has no chat", { chatBuild: false }],
    ["it is the browser", { desktop: false }],
  ])("offers nothing when no host was chosen, the default is Chat, but %s (Rust ran it on the terminal)", (_why, change) => {
    settings.defaultHost = "t3_thread";
    Object.assign(host, change);
    toastLaunchRefusal("Agent run could not be started", "terminal_runtime_start_failed", "item-1", handlers());
    expect(lastToast()[1] ?? []).toEqual([]);
  });

  it("offers nothing when no host was chosen and the default is Terminal", () => {
    settings.defaultHost = "terminal";
    toastLaunchRefusal("Agent run could not be started", "terminal_runtime_start_failed", "item-1", handlers());
    expect(lastToast()[1] ?? []).toEqual([]);
  });

  it("names T3 Code in an attached launch, with Retry and Run in terminal, never a restart", () => {
    host.attached = true;
    toastLaunchRefusal("Agent run could not be started", "chat_host_unavailable", "item-1", handlers(), {
      host: "t3_thread",
    });
    const [message, actions] = lastToast();
    expect(message).toBe(
      "Agent run could not be started: T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.",
    );
    expect(actions?.map((action) => action.label)).toEqual(["Retry", "Run in terminal"]);
  });

  it("keeps the built-in sentence for the built-in host", () => {
    toastLaunchRefusal("Agent run could not be started", "chat_host_unavailable", "item-1", handlers(), {
      host: "t3_thread",
    });
    expect(lastToast()[0]).toBe("Agent run could not be started: Chat host is not running.");
  });
});
