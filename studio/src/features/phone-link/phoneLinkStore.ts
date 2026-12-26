import { studioRuntime, type PhoneLinkRuntime, type PhoneLinkStatus } from "../../runtime";
import { createApolloStore } from "../../shared/apollo/localState";

/**
 * The phone link's status as one client-only Apollo row. It never holds a
 * pairing code: that lives only in the code panel's own state.
 */
export interface PhoneLinkState {
  readonly status: PhoneLinkStatus | null;
  /** Why the last read failed. The status kept is the one before it. */
  readonly readError: string | null;
  /** The value the switch is being saved as, or null. */
  readonly switching: boolean | null;
  readonly switchError: string | null;
}

const INITIAL: PhoneLinkState = { status: null, readError: null, switching: null, switchError: null };

const phoneLinkStore = createApolloStore<PhoneLinkState>("phone-link", () => INITIAL);

/** Moves at the start and end of each write, so a read that overlaps one is dropped. */
let writes = 0;

/** The desktop's phone link, or none in browser development. */
export function phoneLinkRuntime(): PhoneLinkRuntime | null {
  return studioRuntime().phoneLink ?? null;
}

/** Whether Settings offers Ticketry's own phone app here. */
export function phoneLinkOffered(): boolean {
  return phoneLinkRuntime() !== null;
}

function sentence(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Reads the status, on mount and every two seconds while a code is shown. */
export async function loadPhoneLink(): Promise<PhoneLinkStatus | null> {
  const runtime = phoneLinkRuntime();
  if (!runtime) return null;
  const before = writes;
  try {
    const status = await runtime.status();
    if (before !== writes) return null;
    phoneLinkStore.setState({ status, readError: null });
    return status;
  } catch (error) {
    if (before === writes) phoneLinkStore.setState({ readError: sentence(error) });
    return null;
  }
}

async function write(run: () => Promise<PhoneLinkStatus>): Promise<void> {
  writes += 1;
  try {
    phoneLinkStore.setState({ status: await run(), readError: null });
  } finally {
    writes += 1;
  }
}

/** Also the way to try again after the port could not be opened. */
export async function setPhoneLinkEnabled(enabled: boolean): Promise<void> {
  const runtime = phoneLinkRuntime();
  if (!runtime) return;
  phoneLinkStore.setState({ switching: enabled, switchError: null });
  try {
    await write(() => runtime.setEnabled(enabled));
  } catch (error) {
    phoneLinkStore.setState({ switchError: sentence(error) });
  } finally {
    phoneLinkStore.setState({ switching: null });
  }
}

export async function removePhone(deviceId: string): Promise<void> {
  const runtime = phoneLinkRuntime();
  if (runtime) await write(() => runtime.removeDevice(deviceId));
}

export function usePhoneLink(): PhoneLinkState {
  return phoneLinkStore();
}

/** Test seam: forget the status. */
export function resetPhoneLinkStoreForTests(): void {
  writes += 1;
  phoneLinkStore.setState(INITIAL, true);
}
