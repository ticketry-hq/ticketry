import type { Connection } from "../phoneData";

/** A phone changes networks and Macs restart; a blink is not worth a banner. */
export const OFFLINE_GRACE_MS = 3_000;

export interface ConnectionStatus {
  live(): void;
  /** An attempt or a stream failed. Says offline only once the grace passes. */
  lost(): void;
  removed(): void;
  needsUpdate(): void;
  cancel(): void;
}

/**
 * Turns what the connection sees into what a person is told. `lastLiveAt` is
 * how old a saved board is, for a phone that opens while its Mac sleeps.
 */
export function createConnectionStatus(
  publish: (connection: Connection) => void,
  lastLiveAt: string | null = null,
): ConnectionStatus {
  let state: Connection["state"] = "connecting";
  let grace: ReturnType<typeof setTimeout> | null = null;
  let seenAt = lastLiveAt;

  const settle = (connection: Connection) => {
    if (grace) clearTimeout(grace);
    grace = null;
    if (state === connection.state) return;
    state = connection.state;
    publish(connection);
  };

  return {
    live: () => settle({ state: "live" }),
    lost() {
      const now = new Date().toISOString();
      if (state === "live") seenAt = now;
      if (grace || state === "offline") return;
      const since = seenAt ?? now;
      grace = setTimeout(() => settle({ state: "offline", since }), OFFLINE_GRACE_MS);
    },
    removed: () => settle({ state: "removed" }),
    needsUpdate: () => settle({ state: "needs_update" }),
    cancel() {
      if (grace) clearTimeout(grace);
      grace = null;
    },
  };
}
