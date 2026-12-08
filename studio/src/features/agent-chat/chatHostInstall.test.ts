import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
} from "../../test/chatHostInstallFixture";
import {
  CHECKING_REREAD_MS,
  CHECKING_REREADS,
  chatHostInstallStore,
  installBlocksChat,
  readChatOffered,
  resetChatHostInstallForTests,
  runChatHostInstallCommand,
  startChatHostInstall,
  useChatOffered,
} from "./chatHostInstall";

const gate = vi.hoisted(() => ({ available: true }));
vi.mock("./chatTabGate", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./chatTabGate")>()),
  chatAvailable: () => gate.available,
}));

async function settle() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("chat host install row (D-43, D-46)", () => {
  beforeEach(() => {
    gate.available = true;
    vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  afterEach(() => {
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("reads the status explicitly after subscribing, and events then write the row", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    const status = vi.spyOn(install.runtime, "status");
    installChatHostRuntime(install);
    startChatHostInstall();
    await settle();
    expect(status).toHaveBeenCalledTimes(1);
    expect(chatHostInstallStore.getState().status?.state).toBe("notInstalled");
    act(() => install.emit(installStatus("downloading")));
    expect(chatHostInstallStore.getState().status?.state).toBe("downloading");
  });

  it("never lets a late read overwrite a newer event", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    let answer: (value: ReturnType<typeof installStatus>) => void = () => {};
    vi.spyOn(install.runtime, "status").mockImplementation(() => new Promise((done) => { answer = done; }));
    installChatHostRuntime(install);
    startChatHostInstall();
    await settle();
    act(() => install.emit(installStatus("downloading")));
    await act(async () => answer(installStatus("notInstalled")));
    expect(chatHostInstallStore.getState().status?.state).toBe("downloading");
  });

  it("re-reads while checking (a refused launch emits nothing), up to the cap", async () => {
    vi.useFakeTimers();
    const install = fakeInstallRuntime(installStatus("checking"));
    const status = vi.spyOn(install.runtime, "status");
    installChatHostRuntime(install);
    startChatHostInstall();
    await settle();
    install.set(installStatus("external"));
    await act(async () => { await vi.advanceTimersByTimeAsync(CHECKING_REREAD_MS); });
    expect(chatHostInstallStore.getState().status?.state).toBe("external");
    const reads = status.mock.calls.length;
    await act(async () => { await vi.advanceTimersByTimeAsync(CHECKING_REREAD_MS * 3); });
    expect(status.mock.calls.length).toBe(reads);
  });

  it("stops re-reading after the cap when the status stays checking", async () => {
    vi.useFakeTimers();
    const install = fakeInstallRuntime(installStatus("checking"));
    const status = vi.spyOn(install.runtime, "status");
    installChatHostRuntime(install);
    startChatHostInstall();
    await settle();
    await act(async () => { await vi.advanceTimersByTimeAsync(CHECKING_REREAD_MS * (CHECKING_REREADS + 5)); });
    expect(status).toHaveBeenCalledTimes(CHECKING_REREADS + 1);
  });

  it("retries a failed first read, so the row is not left empty", async () => {
    vi.useFakeTimers();
    const install = fakeInstallRuntime(installStatus("installed"));
    vi.spyOn(install.runtime, "status").mockRejectedValueOnce(new Error("not yet"));
    installChatHostRuntime(install);
    startChatHostInstall();
    await settle();
    expect(chatHostInstallStore.getState().status).toBeNull();
    await act(async () => { await vi.advanceTimersByTimeAsync(CHECKING_REREAD_MS); });
    expect(chatHostInstallStore.getState().status?.state).toBe("installed");
  });

  it.each([
    ["supported", installStatus("notInstalled"), true],
    ["unsupported", installStatus("unsupported"), false],
  ] as const)("useChatOffered: %s", async (_name, status, offered) => {
    installChatHostRuntime(fakeInstallRuntime(status));
    const { result } = renderHook(() => useChatOffered());
    expect(result.current).toBe(false);
    await settle();
    expect(result.current).toBe(offered);
  });

  it("useChatOffered is chatAvailable() where the runtime installs nothing (browser)", () => {
    installChatHostRuntime(null);
    expect(renderHook(() => useChatOffered()).result.current).toBe(true);
    gate.available = false;
    expect(renderHook(() => useChatOffered()).result.current).toBe(false);
  });

  it("readChatOffered waits for the status when the row is empty", async () => {
    installChatHostRuntime(fakeInstallRuntime(installStatus("unsupported")));
    await expect(readChatOffered()).resolves.toBe(false);
    resetChatHostInstallForTests();
    installChatHostRuntime(fakeInstallRuntime(installStatus("installed")));
    await expect(readChatOffered()).resolves.toBe(true);
    uninstallChatHostRuntime();
    resetChatHostInstallForTests();
    installChatHostRuntime(null);
    await expect(readChatOffered()).resolves.toBe(true);
  });

  it("commands return refusals and leave the state to events", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    install.refusals.reinstall = "busy";
    installChatHostRuntime(install);
    await expect(runChatHostInstallCommand("reinstall")).resolves.toBe("busy");
    await expect(runChatHostInstallCommand("cancel")).resolves.toBeNull();
    expect(install.calls).toEqual(["reinstall", "cancel"]);
    expect(chatHostInstallStore.getState().status).toBeNull();
    vi.spyOn(install.runtime, "install").mockRejectedValueOnce(new Error("ipc"));
    await expect(runChatHostInstallCommand("install")).resolves.toBe("commandFailed");
  });

  it("only installed and external let host state through", () => {
    expect(installBlocksChat(null)).toBe(false);
    expect(installBlocksChat(installStatus("installed"))).toBe(false);
    expect(installBlocksChat(installStatus("external"))).toBe(false);
    expect(installBlocksChat(installStatus("checking"))).toBe(true);
    expect(installBlocksChat(installStatus("failed"))).toBe(true);
  });
});
