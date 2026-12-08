import type { ChatHostStatus } from "./contract";
import { parseChatHostStatus } from "./chatHostStatusPayload";

/**
 * The Settings Phone section's runtime: the six desktop phone commands and the
 * T3 Connect refresh event. Present only on desktop builds that can supervise
 * a chat host. No type here has a credential, token or pairing URL field: a
 * pairing code reaches the page only as its QR image.
 */
export interface PhoneAccessRuntime {
  read(): Promise<PhoneOverview>;
  saveRoute(route: PhoneRoute): Promise<PhoneOverview>;
  createPairing(): Promise<PhonePairingView>;
  checkPairing(id: string): Promise<PhonePairingCheck>;
  withdrawPairing(id: string): Promise<void>;
  revokeDevice(sessionId: string): Promise<PhoneRevokeResult>;
  /** Each finished T3 Connect refresh. Resolves once listening; returns its release. */
  subscribeConnectStatus(listener: (status: PhoneConnectStatusEvent) => void): Promise<() => void>;
}

/** Every refusal crosses as a code: `hostNotReady`, `invalidAddress.<why>`, `noChatHost.<reason>`… */
export class PhoneAccessFailure extends Error {
  constructor(readonly code: string) {
    super(code);
    this.name = "PhoneAccessFailure";
  }
}

export type PhoneRoute =
  | { readonly kind: "notSet" }
  | { readonly kind: "address"; readonly origin: string }
  | { readonly kind: "t3Connect"; readonly lastOrigin?: string };

export type PhoneAddressCheck =
  | { readonly verdict: "reaches" | "otherServer" | "notT3" | "unreachable" }
  | { readonly verdict: "protocolDiffers"; readonly found: number };

export interface T3ConnectStatus {
  readonly authenticated: boolean;
  readonly linked: boolean;
  readonly revoked: boolean;
  readonly reachable: boolean | null;
}

export interface PhoneDevice {
  readonly sessionId: string;
  readonly deviceType: string | null;
  readonly os: string | null;
  readonly browser: string | null;
  readonly issuedAt: string | null;
  readonly lastConnectedAt: string | null;
  readonly expiresAt: string | null;
}

export interface TailscaleGuide {
  readonly command: string;
  readonly removeCommand: string;
  readonly alternateCommand: string;
  readonly alternateRemoveCommand: string;
}

export interface ConnectGuide {
  readonly executable: string;
  readonly t3Home: string;
}

export interface PhoneConnectStatusEvent {
  readonly connect: T3ConnectStatus | null;
  readonly connectError: string | null;
  readonly checking: boolean;
}

export interface PhoneOverview {
  readonly host: ChatHostStatus;
  readonly route: PhoneRoute;
  readonly routeError: string | null;
  readonly addressCheck: PhoneAddressCheck | null;
  readonly connect: T3ConnectStatus | null;
  readonly connectError: string | null;
  readonly connectChecking: boolean;
  readonly devices: readonly PhoneDevice[] | null;
  readonly devicesError: string | null;
  readonly sidecarPort: number;
  readonly tailscale: TailscaleGuide;
  readonly connectGuide: ConnectGuide;
  readonly phoneApp: { readonly protocol: number; readonly checkedForServer: string };
}

export interface PhonePairingView {
  readonly id: string;
  readonly expiresAt: string;
  /** `data:image/svg+xml…`: the only form a pairing link takes on the page. */
  readonly qrImage: string;
}

export type PhonePairingCheck =
  | { readonly state: "open" | "withdrawn" }
  | { readonly state: "paired" | "expired"; readonly devices: readonly PhoneDevice[] };

export interface PhoneRevokeResult {
  readonly outcome: "revoked" | "alreadyGone";
  /** Absent when the list could not be read after the revoke. */
  readonly devices: readonly PhoneDevice[] | null;
}

type Payload = Record<string, unknown>;

function object(value: unknown, what: string): Payload {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new PhoneAccessFailure(`unreadable.${what}`);
  }
  return value as Payload;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

function requiredText(value: unknown, what: string): string {
  const found = text(value);
  if (found === null) throw new PhoneAccessFailure(`unreadable.${what}`);
  return found;
}

function parseRoute(value: unknown): PhoneRoute {
  const route = object(value, "route");
  if (route.kind === "notSet") return { kind: "notSet" };
  if (route.kind === "address") return { kind: "address", origin: requiredText(route.origin, "route") };
  if (route.kind === "t3Connect") {
    const lastOrigin = text(route.lastOrigin);
    return lastOrigin ? { kind: "t3Connect", lastOrigin } : { kind: "t3Connect" };
  }
  throw new PhoneAccessFailure("unreadable.route");
}

const SIMPLE_VERDICTS = new Set(["reaches", "otherServer", "notT3", "unreachable"]);

function parseAddressCheck(value: unknown): PhoneAddressCheck | null {
  if (value === null || value === undefined) return null;
  const check = object(value, "addressCheck");
  if (typeof check.verdict === "string" && SIMPLE_VERDICTS.has(check.verdict)) {
    return { verdict: check.verdict as "reaches" | "otherServer" | "notT3" | "unreachable" };
  }
  if (check.verdict === "protocolDiffers" && typeof check.found === "number") {
    return { verdict: "protocolDiffers", found: check.found };
  }
  throw new PhoneAccessFailure("unreadable.addressCheck");
}

function parseConnect(value: unknown): T3ConnectStatus | null {
  if (value === null || value === undefined) return null;
  const connect = object(value, "connect");
  return {
    authenticated: connect.authenticated === true,
    linked: connect.linked === true,
    revoked: connect.revoked === true,
    reachable: typeof connect.reachable === "boolean" ? connect.reachable : null,
  };
}

function parseDevice(value: unknown): PhoneDevice {
  const device = object(value, "device");
  return {
    sessionId: requiredText(device.sessionId, "device"),
    deviceType: text(device.deviceType),
    os: text(device.os),
    browser: text(device.browser),
    issuedAt: text(device.issuedAt),
    lastConnectedAt: text(device.lastConnectedAt),
    expiresAt: text(device.expiresAt),
  };
}

function parseDevices(value: unknown): readonly PhoneDevice[] | null {
  if (value === null || value === undefined) return null;
  if (!Array.isArray(value)) throw new PhoneAccessFailure("unreadable.devices");
  return value.map(parseDevice);
}

/** The `phone-connect-status` event payload. */
export function parsePhoneConnectStatusEvent(value: unknown): PhoneConnectStatusEvent {
  const event = object(value, "connectStatus");
  return {
    connect: parseConnect(event.connect),
    connectError: text(event.connectError),
    checking: event.checking === true,
  };
}

export function parsePhoneOverview(value: unknown): PhoneOverview {
  const overview = object(value, "overview");
  const tailscale = object(overview.tailscale, "tailscale");
  const connectGuide = object(overview.connectGuide, "connectGuide");
  const phoneApp = object(overview.phoneApp, "phoneApp");
  if (typeof overview.sidecarPort !== "number" || typeof phoneApp.protocol !== "number") {
    throw new PhoneAccessFailure("unreadable.overview");
  }
  return {
    host: parseChatHostStatus(overview.host),
    route: parseRoute(overview.route),
    routeError: text(overview.routeError),
    addressCheck: parseAddressCheck(overview.addressCheck),
    connect: parseConnect(overview.connect),
    connectError: text(overview.connectError),
    connectChecking: overview.connectChecking === true,
    devices: parseDevices(overview.devices),
    devicesError: text(overview.devicesError),
    sidecarPort: overview.sidecarPort,
    tailscale: {
      command: requiredText(tailscale.command, "tailscale"),
      removeCommand: requiredText(tailscale.removeCommand, "tailscale"),
      alternateCommand: requiredText(tailscale.alternateCommand, "tailscale"),
      alternateRemoveCommand: requiredText(tailscale.alternateRemoveCommand, "tailscale"),
    },
    connectGuide: {
      executable: requiredText(connectGuide.executable, "connectGuide"),
      t3Home: requiredText(connectGuide.t3Home, "connectGuide"),
    },
    phoneApp: {
      protocol: phoneApp.protocol,
      checkedForServer: requiredText(phoneApp.checkedForServer, "phoneApp"),
    },
  };
}

/** Accepts only an SVG data URI as the QR: nothing else may carry the link. */
export function parsePhonePairingView(value: unknown): PhonePairingView {
  const pairing = object(value, "pairing");
  const qrImage = requiredText(pairing.qrImage, "pairing");
  if (!qrImage.startsWith("data:image/svg+xml")) throw new PhoneAccessFailure("unreadable.pairing");
  return {
    id: requiredText(pairing.id, "pairing"),
    expiresAt: requiredText(pairing.expiresAt, "pairing"),
    qrImage,
  };
}

export function parsePhonePairingCheck(value: unknown): PhonePairingCheck {
  const check = object(value, "pairingCheck");
  if (check.state === "open" || check.state === "withdrawn") return { state: check.state };
  if (check.state === "paired" || check.state === "expired") {
    return { state: check.state, devices: parseDevices(check.devices) ?? [] };
  }
  throw new PhoneAccessFailure("unreadable.pairingCheck");
}

export function parsePhoneRevokeResult(value: unknown): PhoneRevokeResult {
  const result = object(value, "revoke");
  if (result.outcome !== "revoked" && result.outcome !== "alreadyGone") {
    throw new PhoneAccessFailure("unreadable.revoke");
  }
  return { outcome: result.outcome, devices: parseDevices(result.devices) };
}
