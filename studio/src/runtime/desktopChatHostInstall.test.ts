import { describe, expect, it, vi } from "vitest";
import { desktopChatHostInstall } from "./desktopChatHostInstall";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

const pin = { version: "0.1.14", archiveBytes: 150171916 };
const notInstalled = { state: "notInstalled", partialBytes: 0, complete: false, ...pin };

function fakeInvoke(answers: Record<string, unknown>) {
  return vi.fn(async (command: string) => answers[command]) as unknown as DesktopInvoke & ReturnType<typeof vi.fn>;
}

type Handler = (event: { payload: unknown }) => void;

function fakeListen() {
  const handlers = new Map<string, Handler>();
  const release = vi.fn();
  const listen = vi.fn(async (event: string, handler: Handler) => {
    handlers.set(event, handler);
    return release;
  }) as unknown as DesktopRuntimeListen;
  return { listen, release, emit: (event: string, payload: unknown) => handlers.get(event)?.({ payload }) };
}

describe("desktop chat host install", () => {
  it("sends each command with no arguments and reads its answer", async () => {
    const invoke = fakeInvoke({
      agent_chat_host_install_status: notInstalled,
      agent_chat_host_install: { state: "downloading", received: 0, total: pin.archiveBytes, attempt: 1, ...pin },
      agent_chat_host_install_cancel: notInstalled,
      agent_chat_host_install_from_file: { refused: "busy" },
      agent_chat_host_reinstall: { refused: "notOwned" },
    });
    const install = desktopChatHostInstall(invoke);
    await expect(install.status()).resolves.toMatchObject({ state: "notInstalled" });
    await expect(install.install()).resolves.toMatchObject({ kind: "status", status: { state: "downloading" } });
    await expect(install.cancel()).resolves.toMatchObject({ kind: "status", status: { state: "notInstalled" } });
    await expect(install.installFromFile()).resolves.toEqual({ kind: "refused", refusal: "busy" });
    await expect(install.reinstall()).resolves.toEqual({ kind: "refused", refusal: "notOwned" });
    for (const command of [
      "agent_chat_host_install_status", "agent_chat_host_install", "agent_chat_host_install_cancel",
      "agent_chat_host_install_from_file", "agent_chat_host_reinstall",
    ]) {
      expect(invoke).toHaveBeenCalledWith(command);
    }
  });

  it("reads the status once subscribed, then relays each event", async () => {
    const invoke = fakeInvoke({ agent_chat_host_install_status: notInstalled });
    const events = fakeListen();
    const seen: string[] = [];
    const release = await desktopChatHostInstall(invoke, events.listen).subscribe((status) => seen.push(status.state));
    await vi.waitFor(() => expect(seen).toEqual(["notInstalled"]));
    events.emit("chat-host-install", { state: "verifying", ...pin });
    expect(seen).toEqual(["notInstalled", "verifying"]);
    release();
    expect(events.release).toHaveBeenCalled();
  });

  it("lets an event that arrives before the read win", async () => {
    let answer: (value: unknown) => void = () => {};
    const invoke = vi.fn(() => new Promise((resolve) => { answer = resolve; })) as unknown as DesktopInvoke;
    const events = fakeListen();
    const seen: string[] = [];
    await desktopChatHostInstall(invoke, events.listen).subscribe((status) => seen.push(status.state));
    events.emit("chat-host-install", { state: "installed", ...pin });
    answer(notInstalled);
    await Promise.resolve();
    await Promise.resolve();
    expect(seen).toEqual(["installed"]);
  });
});
