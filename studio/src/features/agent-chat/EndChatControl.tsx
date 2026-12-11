import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type RefObject,
} from "react";
import { apiErrorMessage } from "../../shared/api/errors";
import { endAgentRun } from "../agents/actions/agentRunActions";
import { CHAT_RUN_HOST } from "../agents/status";
import { useEndChatFailures } from "./endChatFailures";

/** A refused end is not a phase: it is kept per run in `useEndChatFailures`. */
type EndPhase =
  | { readonly kind: "idle" }
  | { readonly kind: "confirming" }
  | { readonly kind: "ending" };

const IDLE: EndPhase = { kind: "idle" };

const QUIET_BUTTON =
  "shrink-0 border border-pane-border px-1.5 text-xs text-text-secondary hover:border-focus-accent hover:text-focus-accent focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent";
const DANGER_BUTTON =
  "shrink-0 border border-lifecycle-danger px-1.5 text-xs text-lifecycle-danger hover:bg-lifecycle-danger/10 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent";

/** Keeps a click inside the control from also selecting the row under it. */
function contained(handler: () => void) {
  return (event: MouseEvent) => {
    event.stopPropagation();
    handler();
  };
}

/**
 * Keeps focus where it is on a mouse press. WebKit (the macOS desktop app)
 * does not focus a pressed button: focus would go to the row or nowhere, the
 * confirm would read that as leaving and close before the click landed.
 */
function holdFocus(event: MouseEvent): void {
  event.preventDefault();
}

/**
 * End on a live chat's Conversations row. Ending stops the chat's turn and
 * cannot be undone, so it asks first: "End" turns into "End chat" / "Keep".
 * While the end is sent the row says "Ending…" and keeps the keyboard; a
 * refused end stays with the run, "Not ended" with Retry focused, until it
 * is retried. Once ended, the row shows its end and this control goes away.
 */
export function EndChatControl({
  runId,
  title,
  returnFocusRef,
}: {
  runId: string;
  title: string;
  returnFocusRef?: RefObject<HTMLElement>;
}) {
  const [phase, setPhase] = useState<EndPhase>(IDLE);
  const failure = useEndChatFailures((state) => state.failures[runId] ?? null);
  const confirmRef = useRef<HTMLButtonElement>(null);
  const endingRef = useRef<HTMLButtonElement>(null);
  const retryRef = useRef<HTMLButtonElement>(null);
  // Set when this control's own end was refused: Retry takes the keyboard once.
  const focusRetry = useRef(false);
  // The row the control sits in: the keyboard goes back there afterwards.
  const rowRef = useRef<HTMLElement | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    // Set again on setup: StrictMode runs the cleanup once before the real mount.
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    if (phase.kind === "confirming") confirmRef.current?.focus({ preventScroll: true });
  }, [phase.kind]);

  // Before paint, so the keyboard never falls to the page between the
  // pressed button and the one that replaces it.
  useLayoutEffect(() => {
    if (phase.kind === "ending") {
      endingRef.current?.focus({ preventScroll: true });
    } else if (phase.kind === "idle" && failure !== null && focusRetry.current) {
      focusRetry.current = false;
      retryRef.current?.focus({ preventScroll: true });
    }
  }, [phase.kind, failure]);

  async function end(): Promise<void> {
    setPhase({ kind: "ending" });
    const failures = useEndChatFailures.getState();
    try {
      await endAgentRun(runId, CHAT_RUN_HOST);
      failures.clearFailure(runId);
      returnToRow();
      if (mounted.current) setPhase(IDLE);
    } catch (error) {
      console.warn("[agent-chat] chat was not ended", error);
      focusRetry.current = mounted.current;
      failures.recordFailure(runId, apiErrorMessage(error));
      if (mounted.current) setPhase(IDLE);
    }
  }

  function returnToRow(): void {
    const target = rowRef.current;
    if (target?.isConnected && (mounted.current || document.activeElement === document.body)) {
      target.focus({ preventScroll: true });
    }
  }

  function keep(): void {
    setPhase(IDLE);
    returnToRow();
  }

  function confirm(event: MouseEvent<HTMLElement>): void {
    event.stopPropagation();
    rowRef.current = event.currentTarget.closest<HTMLElement>('[role="treeitem"]') ?? returnFocusRef?.current ?? null;
    setPhase({ kind: "confirming" });
  }

  // The row's tree owns arrows and Enter; on these buttons Enter and Space
  // activate the button (the global keymap lets data-conversation-end through).
  function onKeyDown(event: KeyboardEvent): void {
    if (event.key === "Escape" && phase.kind === "confirming") {
      event.preventDefault();
      event.stopPropagation();
      keep();
      return;
    }
    if (event.key === "Enter" || event.key === " ") event.stopPropagation();
  }

  if (phase.kind === "confirming") {
    return (
      <span
        role="group"
        aria-label={`End ${title}?`}
        onKeyDown={onKeyDown}
        onMouseDown={holdFocus}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setPhase(IDLE);
        }}
        className="ml-2 flex shrink-0 items-center gap-1 text-xs text-text-secondary"
      >
        <span>End this chat?</span>
        <button
          ref={confirmRef}
          type="button"
          data-conversation-end
          title="Stops the chat's turn. The chat stays readable."
          onClick={contained(() => void end())}
          className={DANGER_BUTTON}
        >
          End chat
        </button>
        <button type="button" data-conversation-end onClick={contained(keep)} className={QUIET_BUTTON}>
          Keep
        </button>
      </span>
    );
  }
  if (phase.kind === "ending") {
    // A button, aria-disabled: it holds the keyboard the pressed button had.
    return (
      <span role="status" className="ml-2 flex shrink-0 items-center text-xs text-text-muted">
        <button
          ref={endingRef}
          type="button"
          data-conversation-end
          aria-disabled="true"
          aria-busy="true"
          onClick={(event) => event.stopPropagation()}
          onKeyDown={onKeyDown}
          className="flex shrink-0 cursor-not-allowed items-center gap-1 px-1.5 text-xs text-text-muted focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent"
        >
          <span
            aria-hidden="true"
            className="size-2.5 border-2 border-text-muted border-t-transparent motion-safe:animate-spin"
          />
          Ending…
        </button>
      </span>
    );
  }
  if (failure !== null) {
    return (
      <span
        role="alert"
        title={failure}
        onKeyDown={onKeyDown}
        className="ml-2 flex shrink-0 items-center gap-1 text-xs text-lifecycle-danger"
      >
        <span>
          <span aria-hidden="true">! </span>
          Not ended
          <span className="sr-only">: {failure}</span>
        </span>
        <button
          ref={retryRef}
          type="button"
          data-conversation-end
          aria-label={`Retry ending ${title}`}
          onClick={(event) => {
            event.stopPropagation();
            rowRef.current = event.currentTarget.closest<HTMLElement>('[role="treeitem"]') ?? returnFocusRef?.current ?? null;
            void end();
          }}
          className={QUIET_BUTTON}
        >
          Retry
        </button>
      </span>
    );
  }
  return (
    <button
      type="button"
      data-conversation-end
      aria-label={`End chat: ${title}`}
      title="End this chat"
      onKeyDown={onKeyDown}
      onClick={confirm}
      className={`ml-2 ${QUIET_BUTTON}`}
    >
      End
    </button>
  );
}
