import { vi } from "vitest";
import {
  initializeStudioRuntime,
  studioRuntime,
  type AgentChatRuntime,
  type ChatHostStatus,
  type StudioRuntime,
} from "../runtime";
import type {
  ChatHostInstallReason,
  ChatHostInstallStatus,
} from "../runtime/chatHostInstallPayload";

/** Test fixtures: one install status per state, with the pin's version and size. */
export const PIN_VERSION = "0.1.14";
export const PIN_BYTES = 150_212_345;

const PIN = { version: PIN_VERSION, archiveBytes: PIN_BYTES } as const;

type StateName = ChatHostInstallStatus["state"];

export function installStatus(state: StateName, extra: Record<string, unknown> = {}): ChatHostInstallStatus {
  const defaults: Record<StateName, Record<string, unknown>> = {
    unsupported: {}, external: {}, notOwned: {}, attached: {}, checking: {}, verifying: {},
    installed: {}, damaged: {},
    notInstalled: { partialBytes: 0, complete: false },
    updateNeeded: { installedVersion: "0.1.13", partialBytes: 0 },
    downloading: { received: 58_100_000, total: PIN_BYTES, attempt: 1 },
    retrying: { inSeconds: 4, attempt: 2, reason: "connect" },
    unpacking: { files: 1204, totalFiles: 3169 },
    failed: { reason: "checksumMismatch", partialBytes: 0, needed: null, available: null },
  };
  return { ...PIN, state, ...defaults[state], ...extra } as ChatHostInstallStatus;
}

export function failedStatus(reason: ChatHostInstallReason, extra: Record<string, unknown> = {}): ChatHostInstallStatus {
  return installStatus("failed", { reason, ...extra });
}

export const INSTALL_STATE_NAMES: readonly StateName[] = [
  "unsupported", "external", "notOwned", "attached", "checking", "notInstalled", "updateNeeded",
  "downloading", "retrying", "verifying", "unpacking", "installed", "damaged", "failed",
];

export const INSTALL_REASONS: readonly ChatHostInstallReason[] = [
  "offline", "network", "releaseMissing", "insecureRedirect", "sizeMismatch", "checksumMismatch",
  "extractRefused", "treeMismatch", "diskFull", "writeFailed", "wrongFile",
];

/** Every status the UI draws: each state, the paused and complete forms, and each failure. */
export function everyInstallStatus(): ChatHostInstallStatus[] {
  return [
    ...INSTALL_STATE_NAMES.filter((state) => state !== "failed").map((state) => installStatus(state)),
    installStatus("notInstalled", { partialBytes: 58_100_000 }),
    installStatus("notInstalled", { partialBytes: PIN_BYTES, complete: true }),
    installStatus("updateNeeded", { partialBytes: 1_000_000 }),
    installStatus("retrying", { reason: "lost" }),
    ...INSTALL_REASONS.map((reason) => failedStatus(reason)),
  ];
}

/** A fake install runtime: commands answer `answers[command]` (default: the status), events via `emit`. */
export function fakeInstallRuntime(initial: ChatHostInstallStatus) {
  let current = initial;
  const listeners = new Set<(status: ChatHostInstallStatus) => void>();
  const answer = (command: string) => async () => {
    calls.push(command);
    const refusal = refusals[command];
    return refusal
      ? ({ kind: "refused", refusal } as const)
      : ({ kind: "status", status: current } as const);
  };
  const calls: string[] = [];
  const refusals: Record<string, "unsupported" | "external" | "notOwned" | "busy" | undefined> = {};
  const runtime = {
    status: async () => current,
    subscribe: async (listener: (status: ChatHostInstallStatus) => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    install: answer("install"),
    cancel: answer("cancel"),
    installFromFile: answer("installFromFile"),
    reinstall: answer("reinstall"),
  };
  return {
    runtime,
    calls,
    refusals,
    emit(status: ChatHostInstallStatus) {
      current = status;
      for (const listener of listeners) listener(status);
    },
    set(status: ChatHostInstallStatus) {
      current = status;
    },
  };
}

export type FakeInstall = ReturnType<typeof fakeInstallRuntime>;

let previous: StudioRuntime | null = null;

/**
 * Installs a desktop-like chat runtime: host status `host` (Ready unless
 * given) and, unless `install` is null, an install member. Returns the
 * fakes; `uninstallChatHostRuntime` puts the earlier runtime back.
 */
export function installChatHostRuntime(
  install: FakeInstall | null,
  host: ChatHostStatus = { state: "ready", reason: null, found: null, expected: null },
) {
  const hostListeners = new Set<(status: ChatHostStatus) => void>();
  let current = host;
  const restartHost = vi.fn(async () => true);
  const agentChat: AgentChatRuntime = {
    endpoint: async () => (current.state === "ready"
      ? { origin: "http://127.0.0.1:47912", environmentId: "env-1", threads: {} }
      : null),
    subscribeHostStatus: async (listener) => {
      hostListeners.add(listener);
      listener(current);
      return () => hostListeners.delete(listener);
    },
    restartHost,
    ...(install ? { install: install.runtime } : {}),
  };
  previous ??= studioRuntime();
  initializeStudioRuntime({ ...previous, agentChat });
  return {
    restartHost,
    reportHost(status: ChatHostStatus) {
      current = status;
      for (const listener of hostListeners) listener(status);
    },
  };
}

export function uninstallChatHostRuntime(): void {
  if (previous) initializeStudioRuntime(previous);
  previous = null;
}
