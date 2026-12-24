/**
 * The Mac's side of Ticketry's own phone app, as Settings sees it: whether the
 * phone link listens, a code to pair with, and the paired phones. The phone's
 * side is `src/phone/link/phoneLink.ts`; T3 Code's phone app is `phoneAccess.ts`.
 */
export interface PhoneLinkRuntime {
  status(): Promise<PhoneLinkStatus>;
  setEnabled(enabled: boolean): Promise<PhoneLinkStatus>;
  /** Makes a code that works once, for five minutes. It replaces the last one. */
  createCode(): Promise<PhoneLinkCode>;
  removeDevice(deviceId: string): Promise<PhoneLinkStatus>;
}

export interface PhoneLinkStatus {
  readonly enabled: boolean;
  /** False while it is on but could not open its port; `problem` says why. */
  readonly listening: boolean;
  /** The loopback address the link answers on. */
  readonly address: string;
  readonly problem: string | null;
  readonly devices: readonly PhoneLinkDevice[];
}

export interface PhoneLinkDevice {
  readonly id: string;
  readonly name: string;
  readonly pairedAt: string;
  /** Null until the phone has made a request after pairing. */
  readonly lastSeenAt: string | null;
}

export interface PhoneLinkCode {
  readonly code: string;
  readonly address: string;
  readonly expiresAt: string;
}

const UNREADABLE = "Ticketry sent an answer this page could not read.";

type Payload = Record<string, unknown>;

function object(value: unknown): Payload {
  if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error(UNREADABLE);
  return value as Payload;
}

function text(value: unknown): string {
  if (typeof value !== "string" || value.length === 0) throw new Error(UNREADABLE);
  return value;
}

function optionalText(value: unknown): string | null {
  return value === null || value === undefined || value === "" ? null : text(value);
}

function parseDevice(value: unknown): PhoneLinkDevice {
  const device = object(value);
  return {
    id: text(device.id),
    name: text(device.name),
    pairedAt: text(device.pairedAt),
    lastSeenAt: optionalText(device.lastSeenAt),
  };
}

export function parsePhoneLinkStatus(value: unknown): PhoneLinkStatus {
  const status = object(value);
  if (typeof status.enabled !== "boolean" || typeof status.listening !== "boolean" || !Array.isArray(status.devices)) {
    throw new Error(UNREADABLE);
  }
  return {
    enabled: status.enabled,
    listening: status.listening,
    address: text(status.address),
    problem: optionalText(status.problem),
    devices: status.devices.map(parseDevice),
  };
}

export function parsePhoneLinkCode(value: unknown): PhoneLinkCode {
  const code = object(value);
  return { code: text(code.code), address: text(code.address), expiresAt: text(code.expiresAt) };
}
