import { vi } from "vitest";
import {
  initializeStudioRuntime,
  studioRuntime,
  type AgentChatRuntime,
  type ChatHostStatus,
  type PhoneAccessRuntime,
  type PhoneConnectStatusEvent,
  type PhoneDevice,
  type PhoneOverview,
  type StudioRuntime,
} from "../runtime";

/** A test QR: the only form a pairing link takes on the page. */
export const TEST_QR = "data:image/svg+xml;base64,PHN2Zy8+";

export const hostStatus = (state: ChatHostStatus["state"], reason: string | null = null): ChatHostStatus => ({
  state,
  reason,
  found: null,
  expected: null,
});

export function phoneDevice(sessionId: string, overrides: Partial<PhoneDevice> = {}): PhoneDevice {
  return {
    sessionId,
    deviceType: "iPhone",
    os: "iOS 18",
    browser: null,
    issuedAt: "2026-12-08T09:00:00Z",
    lastConnectedAt: null,
    expiresAt: null,
    ...overrides,
  };
}

export function phoneOverview(overrides: Partial<PhoneOverview> = {}): PhoneOverview {
  return {
    host: hostStatus("ready"),
    route: { kind: "address", origin: "https://mac.tail.ts.net" },
    routeError: null,
    addressCheck: { verdict: "reaches" },
    connect: null,
    connectError: null,
    connectChecking: false,
    devices: [],
    devicesError: null,
    sidecarPort: 47912,
    tailscale: {
      command: "tailscale serve --bg --https=443 http://127.0.0.1:47912",
      removeCommand: "tailscale serve --https=443 off",
      alternateCommand: "tailscale serve --bg --https=8443 http://127.0.0.1:47912",
      alternateRemoveCommand: "tailscale serve --https=8443 off",
    },
    connectGuide: {
      executable: "/Applications/Ticketry.app/Contents/Resources/t3",
      t3Home: "/Users/me/Library/Application Support/Ticketry/t3",
    },
    phoneApp: { protocol: 2, checkedForServer: "0.1.14" },
    ...overrides,
  };
}

type Mocked<T> = { [K in keyof T]: T[K] & ReturnType<typeof vi.fn> };

export interface FakePhoneHost {
  status: ChatHostStatus;
  phone: Mocked<PhoneAccessRuntime>;
  restartHost: ReturnType<typeof vi.fn>;
  report(status: ChatHostStatus): void;
  emitConnect(event: PhoneConnectStatusEvent): void;
}

/**
 * A fake desktop chat host with the six phone commands, installed as the
 * studio runtime's agentChat. Every phone method is a vi.fn the test drives.
 */
export function installPhoneRuntime(
  overview: PhoneOverview | (() => Promise<PhoneOverview>) = phoneOverview(),
  initial: ChatHostStatus = hostStatus("ready"),
  install?: AgentChatRuntime["install"],
): FakePhoneHost {
  const hostListeners = new Set<(status: ChatHostStatus) => void>();
  const connectListeners = new Set<(event: PhoneConnectStatusEvent) => void>();
  const read = typeof overview === "function" ? overview : async () => overview;
  const phone = {
    read: vi.fn(read),
    saveRoute: vi.fn(async () => phoneOverview()),
    createPairing: vi.fn(async () => ({ id: "pair-1", expiresAt: new Date(Date.now() + 300_000).toISOString(), qrImage: TEST_QR })),
    checkPairing: vi.fn(async () => ({ state: "open" as const })),
    withdrawPairing: vi.fn(async () => undefined),
    revokeDevice: vi.fn(async () => ({ outcome: "revoked" as const, devices: [] })),
    subscribeConnectStatus: vi.fn(async (listener: (event: PhoneConnectStatusEvent) => void) => {
      connectListeners.add(listener);
      return () => connectListeners.delete(listener);
    }),
  } as unknown as Mocked<PhoneAccessRuntime>;
  const host: FakePhoneHost = {
    status: initial,
    phone,
    restartHost: vi.fn(async () => true),
    report(status) {
      host.status = status;
      for (const listener of hostListeners) listener(status);
    },
    emitConnect(event) {
      for (const listener of connectListeners) listener(event);
    },
  };
  const agentChat: AgentChatRuntime = {
    endpoint: async () => (host.status.state === "ready"
      ? { origin: "http://127.0.0.1:47912", environmentId: "env-1", threads: {} }
      : null),
    subscribeHostStatus: async (listener) => {
      hostListeners.add(listener);
      listener(host.status);
      return () => hostListeners.delete(listener);
    },
    restartHost: host.restartHost,
    phone,
    ...(install ? { install } : {}),
  };
  previous ??= studioRuntime();
  initializeStudioRuntime({ ...previous, agentChat });
  return host;
}

let previous: StudioRuntime | null = null;

/** Puts back the runtime that was installed before the first fake. */
export function uninstallPhoneRuntime(): void {
  if (previous) initializeStudioRuntime(previous);
  previous = null;
}
