import { vi } from "vitest";
import {
  initializeStudioRuntime,
  studioRuntime,
  type PhoneLinkDevice,
  type PhoneLinkRuntime,
  type PhoneLinkStatus,
  type StudioRuntime,
} from "../runtime";

export const PHONE_LINK_ADDRESS = "http://127.0.0.1:45210";

export function linkedPhone(id: string, overrides: Partial<PhoneLinkDevice> = {}): PhoneLinkDevice {
  return { id, name: "Test phone", pairedAt: "2026-12-08T09:00:00Z", lastSeenAt: null, ...overrides };
}

export function phoneLinkStatus(overrides: Partial<PhoneLinkStatus> = {}): PhoneLinkStatus {
  return { enabled: true, listening: true, address: PHONE_LINK_ADDRESS, problem: null, devices: [], ...overrides };
}

type Mocked<T> = { [K in keyof T]: T[K] & ReturnType<typeof vi.fn> };

export interface FakePhoneLink extends Mocked<PhoneLinkRuntime> {
  /** What the Mac holds now; a test edits it as the phone would. */
  current: PhoneLinkStatus;
}

let previous: StudioRuntime | null = null;

/** A fake Mac that keeps its own status, installed as the runtime's phone link. */
export function installPhoneLink(initial: PhoneLinkStatus = phoneLinkStatus()): FakePhoneLink {
  const link = { current: initial } as FakePhoneLink;
  const change = (next: Partial<PhoneLinkStatus>) => {
    link.current = { ...link.current, ...next };
    return link.current;
  };
  Object.assign(link, {
    status: vi.fn(async () => link.current),
    setEnabled: vi.fn(async (enabled: boolean) => change({ enabled, listening: enabled, problem: null })),
    createCode: vi.fn(async () => ({
      code: "ABCD-2345",
      address: PHONE_LINK_ADDRESS,
      expiresAt: new Date(Date.now() + 300_000).toISOString(),
    })),
    removeDevice: vi.fn(async (id: string) =>
      change({ devices: link.current.devices.filter((device) => device.id !== id) })),
  });
  previous ??= studioRuntime();
  initializeStudioRuntime({ ...previous, phoneLink: link });
  return link;
}

/** Puts back the runtime that was installed before the first fake. */
export function uninstallPhoneLink(): void {
  if (previous) initializeStudioRuntime(previous);
  previous = null;
}
