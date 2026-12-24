/** Facts come in bursts: one move writes several. */
export const RELOAD_DEBOUNCE_MS = 300;

export interface Reload {
  /** Ask for a load soon. A burst of requests costs one load. */
  request(): void;
  /** Load now. Rejects when the load does. */
  now(): Promise<void>;
  /** Load again if the last one failed or never ran. */
  settleDebt(): void;
  cancel(): void;
}

/**
 * One list, reloaded on demand. A request during a load runs another after
 * it, because the running one may have read the rows before they changed. A
 * failed load stays owed until the next connection.
 */
export function createReload(load: () => Promise<void>): Reload {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let running: Promise<void> | null = null;
  let owed = false;
  let epoch = 0;

  const run = (): Promise<void> => {
    if (timer) clearTimeout(timer);
    timer = null;
    owed = false;
    const era = epoch;
    running = load().catch((error: unknown) => {
      if (era === epoch) owed = true;
      throw error;
    }).finally(() => {
      if (era === epoch) running = null;
    });
    return running;
  };

  const request = () => {
    owed = true;
    timer ??= setTimeout(() => {
      timer = null;
      if (running) void running.catch(() => {}).then(request);
      else void run().catch(() => {});
    }, RELOAD_DEBOUNCE_MS);
  };

  return {
    request,
    now: async () => {
      // The rows of a load already under way may predate the caller's reason.
      await running?.catch(() => {});
      return running ?? run();
    },
    settleDebt() {
      if (owed) request();
    },
    cancel() {
      epoch += 1;
      if (timer) clearTimeout(timer);
      timer = null;
      running = null;
      owed = false;
    },
  };
}
