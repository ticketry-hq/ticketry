import { describe, expect, it, vi } from "vitest";
import { CHAT_NOT_BUILT, desktopAgentChat } from "./desktopAgentChat";
import type { DesktopInvoke } from "./desktopRuntime";

function refusing(message: string): DesktopInvoke {
  return vi.fn(async () => { throw message; }) as unknown as DesktopInvoke;
}

describe("desktop chat host Retry", () => {
  it("reads no host, not a failure, when there is none to restart or chat is not built in", async () => {
    await expect(desktopAgentChat(refusing("no supervised chat host is running")).restartHost())
      .resolves.toBe(false);
    await expect(desktopAgentChat(refusing("agent chat is not part of this build")).restartHost())
      .resolves.toBe(false);
  });

  it("passes any other refusal on", async () => {
    await expect(desktopAgentChat(refusing("the chat host is busy")).restartHost())
      .rejects.toBe("the chat host is busy");
  });
});

it("selects and opens a remote chat using only its Board run identity", async () => {
  const invoke = vi.fn(async () => {});
  const remote = desktopAgentChat(invoke as unknown as DesktopInvoke).remoteViews;
  const runId = "board:office:run";
  await remote?.select(runId, 9);
  await remote?.openInT3?.(runId);
  expect(invoke.mock.calls).toEqual([
    ["agent_chat_select", { runId, selection: 9 }],
    ["agent_chat_open_remote_in_t3", { runId }],
  ]);
});

describe("desktop phone access", () => {
  it("turns the stub build's sentence into chatNotBuilt and passes other codes through", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const stub = desktopAgentChat(refusing(`${CHAT_NOT_BUILT}`)).phone;
    await expect(stub?.read()).rejects.toMatchObject({ code: "chatNotBuilt" });
    const noHost = desktopAgentChat(refusing("noChatHost.needsMacOS14")).phone;
    await expect(noHost?.read()).rejects.toMatchObject({ code: "noChatHost.needsMacOS14" });
  });

  it("sends each phone command with its arguments", async () => {
    const invoke = vi.fn(async (command: string) => {
      if (command === "phone_pairing_check") return { state: "open" };
      if (command === "phone_device_revoke") return { outcome: "revoked", devices: null };
      return null;
    });
    const phone = desktopAgentChat(invoke as unknown as DesktopInvoke).phone;
    await phone?.checkPairing("p-1");
    await phone?.withdrawPairing("p-1");
    await phone?.revokeDevice("s-1");
    expect(invoke).toHaveBeenCalledWith("phone_pairing_check", { id: "p-1" });
    expect(invoke).toHaveBeenCalledWith("phone_pairing_withdraw", { id: "p-1" });
    expect(invoke).toHaveBeenCalledWith("phone_device_revoke", { sessionId: "s-1" });
  });
});

describe("desktop chat host install", () => {
  it("is composed into the desktop runtime and answers the stub build's unsupported", async () => {
    const invoke = vi.fn(async (command: string) =>
      command === "agent_chat_host_install_status" ? { state: "unsupported" } : { refused: "unsupported" });
    const install = desktopAgentChat(invoke as unknown as DesktopInvoke).install;
    await expect(install?.status()).resolves.toMatchObject({ state: "unsupported" });
    await expect(install?.install()).resolves.toEqual({ kind: "refused", refusal: "unsupported" });
  });
});
