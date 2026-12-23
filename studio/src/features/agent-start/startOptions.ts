import { useEffect } from "react";
import { studioRuntime } from "../../runtime";
import type { LaunchOptions, LaunchOptionsRuntime } from "../../runtime/launchOptions";
import { createApolloStore } from "../../shared/apollo/localState";

/** Accounts and models change in T3 Code, so an older list is read again. */
const STALE_AFTER_MS = 60_000;

interface StartOptionsHolding {
  readonly options: LaunchOptions | null;
  readonly loading: boolean;
  readonly failed: boolean;
  readonly readAt: number;
}

const store = createApolloStore<StartOptionsHolding>("agent-start-options", () => ({
  options: null, loading: false, failed: false, readAt: 0,
}));

const reading = new WeakMap<LaunchOptionsRuntime, Promise<void>>();

/** Ask every Mac what it can run; a request already out is shared. */
export function readStartOptions(): Promise<void> {
  const runtime = studioRuntime().launchOptions;
  if (!runtime) return Promise.resolve();
  const current = reading.get(runtime);
  if (current) return current;
  store.setState({ loading: true });
  const read = runtime.read().then(
    (options) => store.setState({ options, loading: false, failed: false, readAt: Date.now() }),
    () => store.setState({ loading: false, failed: true, readAt: Date.now() }),
  ).finally(() => reading.delete(runtime));
  reading.set(runtime, read);
  return read;
}

export function refreshStaleStartOptions(): void {
  if (Date.now() - store.getState().readAt > STALE_AFTER_MS) void readStartOptions();
}

/** What each Mac can run, kept from the last answer while a new one is read. */
export function useStartOptions(): StartOptionsHolding & { readonly offered: boolean } {
  const holding = store();
  useEffect(refreshStaleStartOptions, []);
  return { ...holding, offered: Boolean(studioRuntime().launchOptions) };
}
