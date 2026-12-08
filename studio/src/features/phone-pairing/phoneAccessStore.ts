import {
  PhoneAccessFailure,
  studioRuntime,
  type PhoneAccessRuntime,
  type PhoneConnectStatusEvent,
  type PhoneDevice,
  type PhoneOverview,
  type PhoneRoute,
} from "../../runtime";
import { createApolloStore } from "../../shared/apollo/localState";
import { chatAvailable } from "../agent-chat";

/**
 * The Phone overview as one client-only Apollo row (D-69). It never holds a
 * QR image or a pairing id: those live only in the pairing hook's state.
 */
export interface PhoneAccessState {
  readonly overview: PhoneOverview | null;
  readonly loading: boolean;
  /** A refused read: a wire code such as `noChatHost.needsMacOS14` or `chatNotBuilt`. */
  readonly loadError: string | null;
  readonly saving: boolean;
  readonly saveError: string | null;
  /** Bumped when a route save starts: a shown pairing code is withdrawn. */
  readonly routeRevision: number;
  /** Bumped by each `phone-connect-status` event. */
  readonly connectRevision: number;
}

const INITIAL: PhoneAccessState = {
  overview: null,
  loading: false,
  loadError: null,
  saving: false,
  saveError: null,
  routeRevision: 0,
  connectRevision: 0,
};

export const phoneAccessStore = createApolloStore<PhoneAccessState>("phone-access", () => INITIAL);

/** Counts reads and saves, so a late answer never overwrites a newer one. */
let revision = 0;
let lastConnectEvent: PhoneConnectStatusEvent | null = null;

/** The phone runtime, or none (browser development: the desktop-only state). */
export function phoneRuntime(): PhoneAccessRuntime | null {
  return chatAvailable() ? (studioRuntime().agentChat?.phone ?? null) : null;
}

function code(error: unknown): string {
  return error instanceof PhoneAccessFailure ? error.code : "unreadable";
}

/**
 * An event that arrived while a read was in flight is newer than the read's
 * cached T3 Connect view, so it wins over a read still marked checking.
 */
function withLatestConnect(overview: PhoneOverview, connectRevisionAtStart: number): PhoneOverview {
  const event = lastConnectEvent;
  if (!event || !overview.connectChecking) return overview;
  if (phoneAccessStore.getState().connectRevision === connectRevisionAtStart) return overview;
  return {
    ...overview,
    connect: event.connect,
    connectError: event.connectError,
    connectChecking: event.checking,
  };
}

/** Reads the overview: on mount, on Ready, on Retry, after addressNotUsable. */
export async function loadPhoneAccess(): Promise<void> {
  const runtime = phoneRuntime();
  if (!runtime) return;
  const started = ++revision;
  const connectAtStart = phoneAccessStore.getState().connectRevision;
  phoneAccessStore.setState({ loading: true, loadError: null });
  try {
    const overview = await runtime.read();
    if (started !== revision) return;
    phoneAccessStore.setState({
      overview: withLatestConnect(overview, connectAtStart),
      loading: false,
      loadError: null,
    });
  } catch (error) {
    if (started !== revision) return;
    phoneAccessStore.setState({ loading: false, loadError: code(error) });
  }
}

/**
 * Saves the route (Save, and a mode switch, which saves at once). A failed
 * save keeps the route in effect and records its code.
 */
export async function savePhoneRoute(route: PhoneRoute): Promise<boolean> {
  const runtime = phoneRuntime();
  if (!runtime) return false;
  const started = ++revision;
  const connectAtStart = phoneAccessStore.getState().connectRevision;
  phoneAccessStore.setState((state) => ({
    saving: true,
    saveError: null,
    routeRevision: state.routeRevision + 1,
  }));
  try {
    const overview = await runtime.saveRoute(route);
    if (started === revision) {
      phoneAccessStore.setState({
        overview: withLatestConnect(overview, connectAtStart),
        saving: false,
        loading: false,
      });
    } else {
      phoneAccessStore.setState({ saving: false });
    }
    return true;
  } catch (error) {
    phoneAccessStore.setState({ saving: false, saveError: code(error) });
    return false;
  }
}

/** Replaces the device list after a pairing or a revoke, without a full read. */
export function applyDevices(devices: readonly PhoneDevice[]): void {
  phoneAccessStore.setState((state) => (state.overview
    ? { overview: { ...state.overview, devices, devicesError: null } }
    : {}));
}

/** Removes one phone when the list after a revoke could not be read. */
export function removeDevice(sessionId: string): void {
  phoneAccessStore.setState((state) => (state.overview?.devices
    ? {
      overview: {
        ...state.overview,
        devices: state.overview.devices.filter((device) => device.sessionId !== sessionId),
      },
    }
    : {}));
}

export function applyConnectStatus(event: PhoneConnectStatusEvent): void {
  lastConnectEvent = event;
  phoneAccessStore.setState((state) => ({
    connectRevision: state.connectRevision + 1,
    overview: state.overview
      ? {
        ...state.overview,
        connect: event.connect,
        connectError: event.connectError,
        connectChecking: event.checking,
      }
      : null,
  }));
}

/** Listens for T3 Connect refreshes; resolves once listening, before any read. */
export async function listenForConnectStatus(): Promise<() => void> {
  const runtime = phoneRuntime();
  if (!runtime) return () => {};
  try {
    return await runtime.subscribeConnectStatus(applyConnectStatus);
  } catch {
    return () => {};
  }
}

export function usePhoneAccess(): PhoneAccessState {
  return phoneAccessStore();
}

/** Test seam: forget the overview and every counter. */
export function resetPhoneAccessStoreForTests(): void {
  revision += 1;
  lastConnectEvent = null;
  phoneAccessStore.setState(INITIAL, true);
}
