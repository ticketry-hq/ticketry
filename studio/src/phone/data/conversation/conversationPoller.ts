import type { RunConversation, UnchangedConversation } from "../../link/runConversation";

export const POLL_MS = 1_500;
/** For a chat where nothing has happened for a while, or that cannot be read. */
export const SLOW_POLL_MS = 5_000;
const QUIET_AFTER_MS = 60_000;

export interface ConversationPollerOptions {
  /** Reads what is newer than `after`; the whole chat when it is null. */
  read(after: number | null): Promise<RunConversation | UnchangedConversation>;
  onConversation(conversation: RunConversation): void;
  /** A read failed. The chat already shown stays. */
  onFailure(error: unknown): void;
}

export interface ConversationPoller {
  start(): void;
  /** Read now, and closely for a while: something just happened. */
  refresh(): void;
  stop(): void;
}

/** Follows one chat while the page is visible. */
export function createConversationPoller(options: ConversationPollerOptions): ConversationPoller {
  let running = false;
  let sequence: number | null = null;
  let changedAt = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let reading = false;
  /** Asked for while a read was under way, which may have missed the reason. */
  let again = false;

  const clear = () => {
    if (timer) clearTimeout(timer);
    timer = null;
  };

  const poll = async () => {
    clear();
    if (!running || document.visibilityState === "hidden") return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    again = false;
    let failed = false;
    try {
      const answer = await options.read(sequence);
      if (running && !("unchanged" in answer)) {
        sequence = answer.sequence;
        changedAt = Date.now();
        options.onConversation(answer);
      }
    } catch (error) {
      failed = true;
      if (running) options.onFailure(error);
    } finally {
      reading = false;
    }
    if (!running) return;
    if (again) {
      void poll();
      return;
    }
    const quiet = failed || Date.now() - changedAt > QUIET_AFTER_MS;
    timer = setTimeout(() => void poll(), quiet ? SLOW_POLL_MS : POLL_MS);
  };

  const refresh = () => {
    changedAt = Date.now();
    void poll();
  };

  return {
    start() {
      if (running) return;
      running = true;
      document.addEventListener("visibilitychange", refresh);
      refresh();
    },
    refresh,
    stop() {
      running = false;
      document.removeEventListener("visibilitychange", refresh);
      clear();
    },
  };
}
