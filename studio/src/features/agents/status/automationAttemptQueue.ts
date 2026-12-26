import type { AttemptChange } from "./automationAttemptRows";

/** Proposed window a burst of attempt facts is gathered in, below perception. */
const BURST_WINDOW_MS = 100;
/** More facts than this in one window are a burst; live work publishes fewer. */
const FACTS_APPLIED_AT_ONCE = 3;

/**
 * Turns a burst of attempt facts into few cache writes.
 *
 * The first few facts in a window are applied at once, so live attempts show as
 * soon as they did without a queue. Facts beyond them are applied together, in
 * order, when the window closes. A workspace with a long history can publish
 * hundreds of attempts while it starts; one write each would re-read the whole
 * holding every time.
 */
export function createAutomationAttemptQueue(
  apply: (changes: readonly AttemptChange[]) => void,
  windowMs = BURST_WINDOW_MS,
) {
  let waiting: AttemptChange[] = [];
  let recent = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const applyWaiting = () => {
    const changes = waiting;
    waiting = [];
    if (changes.length > 0) apply(changes);
    return changes.length > 0;
  };
  const closeWindow = () => {
    // A burst still running opens the next window; a quiet one ends here.
    timer = null;
    if (applyWaiting()) timer = setTimeout(closeWindow, windowMs);
    else recent = 0;
  };

  return {
    record(change: AttemptChange) {
      waiting.push(change);
      recent += 1;
      if (recent <= FACTS_APPLIED_AT_ONCE) applyWaiting();
      timer ??= setTimeout(closeWindow, windowMs);
    },
    /** Applies what is waiting now, before anything that must follow it. */
    flush() {
      recent = 0;
      applyWaiting();
    },
  };
}
