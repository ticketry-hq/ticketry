/**
 * The phone's one live connection: the resumable run status stream, kept open
 * through sleeping Macs and changing networks.
 *
 * It owns when to connect and what state that leaves the phone in. What the
 * stream's frames mean for the board is `boardFeed`'s.
 */
import {
  createStatusStreamClient,
  type StatusStreamClient,
} from "../../../features/agents/status/statusStreamClient";
import { createStatusCursorStore } from "../../../features/agents/status/statusStreamCursors";
import { createAuthoritativeReset } from "../../../features/agents/status/stream/authoritativeReset";
import type { CreateGraphQlTransportProxy } from "../../../runtime/graphQlTransport";
import { PhoneLinkError } from "../../link/phoneLink";
import { phoneLinkFailure } from "../../link/phoneLinkFailure";
import type { Connection } from "../phoneData";
import type { BoardFeed } from "./boardFeed";
import { createConnectionStatus } from "./connectionStatus";

const RECONNECT_BASE_MS = 1_000;
const RECONNECT_CAP_MS = 15_000;
/** Accepting a stream says nothing: only a snapshot proves the Mac is there. */
const ATTEMPT_TIMEOUT_MS = 15_000;
/** A burst of facts about runs no snapshot has shown costs one resync. */
const RESYNC_DEBOUNCE_MS = 250;

export interface LiveConnectionOptions {
  readonly createProxy: CreateGraphQlTransportProxy;
  /** The project to follow. Asked until it answers, then kept. */
  readonly findProject: () => Promise<string>;
  readonly feed: BoardFeed;
  readonly onChange: (connection: Connection) => void;
  /** When a saved board was last live. */
  readonly lastLiveAt?: string | null;
}

export interface LiveConnection {
  start(): void;
  stop(): void;
  /** Connect again now, whatever the backoff says. */
  retry(): void;
}

export function createLiveConnection(options: LiveConnectionOptions): LiveConnection {
  const { feed } = options;
  // Kept across reconnects, so a dropped stream resumes where it stopped.
  const cursors = createStatusCursorStore();
  const status = createConnectionStatus(options.onChange, options.lastLiveAt ?? null);
  let running = false;
  let removed = false;
  let project: string | null = null;
  let client: StatusStreamClient | null = null;
  /** Bumped whenever the current stream is given up; its frames then count for nothing. */
  let generation = 0;
  /** The stream that owns the reset now in flight. */
  let resetGeneration = -1;
  let failures = 0;
  let retryTimer: ReturnType<typeof setTimeout> | null = null;
  let attemptTimer: ReturnType<typeof setTimeout> | null = null;
  let resyncTimer: ReturnType<typeof setTimeout> | null = null;

  const owns = (attempt: number) => running && attempt === generation;

  const release = () => {
    for (const timer of [retryTimer, attemptTimer, resyncTimer]) if (timer) clearTimeout(timer);
    retryTimer = attemptTimer = resyncTimer = null;
    generation += 1;
    const previous = client;
    client = null;
    void previous?.stop().catch(() => {});
  };

  const connect = () => {
    if (!running || removed) return;
    release();
    const attempt = generation;
    attemptTimer = setTimeout(() => {
      if (owns(attempt)) fail(new PhoneLinkError("unreachable", "Your Mac did not answer."));
    }, ATTEMPT_TIMEOUT_MS);
    void open(attempt).catch((error: unknown) => {
      if (owns(attempt)) fail(error);
    });
  };

  const fail = (error: unknown) => {
    release();
    const code = phoneLinkFailure(error)?.code;
    if (code === "removed") {
      removed = true;
      feed.cancel();
      status.removed();
      return;
    }
    if (code === "needs_update") status.needsUpdate();
    else status.lost();
    // Neither side updates itself in a second; look again at the slow pace.
    const base = code === "needs_update"
      ? RECONNECT_CAP_MS
      : Math.min(RECONNECT_CAP_MS, RECONNECT_BASE_MS * 2 ** failures++);
    retryTimer = setTimeout(connect, base + Math.random() * base * 0.25);
  };

  /** The board is as new as the stream. */
  const settled = () => {
    failures = 0;
    status.live();
  };

  const resync = () => {
    resyncTimer ??= setTimeout(connect, RESYNC_DEBOUNCE_MS);
  };

  const reset = createAuthoritativeReset({
    refresh: () => feed.reloadAll(),
    install: (cursor) => {
      client?.acceptBaseline(cursor);
      settled();
    },
    applyEvent: (frame) => {
      if (!feed.apply(frame)) resync();
    },
    owns: () => owns(resetGeneration),
    onFailed: () => fail(new PhoneLinkError("unreachable", "The board could not be read again.")),
  });

  async function open(attempt: number): Promise<void> {
    project ??= await options.findProject();
    if (!owns(attempt)) return;
    feed.follow(project);
    client = createStatusStreamClient({
      projectId: project,
      // The app's Rust outlives a page reload, streams included, so a counter
      // could repeat an id it still holds.
      subscriptionId: `phone-status_${crypto.randomUUID()}`,
      cursors,
      createProxy: options.createProxy,
      handlers: {
        onSnapshot(frame) {
          if (!owns(attempt)) return;
          if (attemptTimer) clearTimeout(attemptTimer);
          attemptTimer = null;
          feed.snapshot(frame);
        },
        onEvent(frame) {
          if (!owns(attempt) || reset.capture(frame)) return;
          if (!feed.apply(frame)) resync();
        },
        onCaughtUp() {
          if (!owns(attempt)) return;
          feed.caughtUp().then(
            () => {
              if (owns(attempt)) settled();
            },
            (error: unknown) => {
              if (owns(attempt)) fail(error);
            },
          );
        },
        onResetRequired(frame) {
          if (!owns(attempt)) return;
          resetGeneration = attempt;
          reset.begin(frame.cursor);
        },
        onFailed(frame) {
          if (owns(attempt)) fail(new Error(frame.message));
        },
        onComplete() {
          if (owns(attempt)) fail(new PhoneLinkError("unreachable", "The live connection ended."));
        },
      },
    });
    await client.start();
  }

  const onVisibility = () => {
    if (document.visibilityState === "visible") connect();
  };

  return {
    start() {
      if (running) return;
      running = true;
      document.addEventListener("visibilitychange", onVisibility);
      // A dead network rarely closes a stream, so replace it once one is back.
      window.addEventListener("online", connect);
      connect();
    },
    stop() {
      if (!running) return;
      running = false;
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("online", connect);
      release();
      reset.cancel();
      feed.cancel();
      status.cancel();
    },
    retry: connect,
  };
}
