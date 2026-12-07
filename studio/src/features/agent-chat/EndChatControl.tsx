import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { apiErrorMessage } from "../../shared/api/errors";
import { endAgentRun } from "../agents/actions/agentRunActions";
import { CHAT_RUN_HOST } from "../agents/status";

type EndPhase =
  | { readonly kind: "idle" }
  | { readonly kind: "confirming" }
  | { readonly kind: "ending" }
  | { readonly kind: "failed"; readonly message: string };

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
 * End on a live chat's Conversations row. Ending stops the chat's turn and
 * cannot be undone, so it asks first: "End" turns into "End chat" / "Keep".
 * While the end is sent the row says "Ending…"; a failure stays on the row
 * with Retry. Once ended, the row shows its end and this control goes away.
 */
export function EndChatControl({ runId, title }: { runId: string; title: string }) {
  const [phase, setPhase] = useState<EndPhase>(IDLE);
  const confirmRef = useRef<HTMLButtonElement>(null);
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

  async function end(): Promise<void> {
    setPhase({ kind: "ending" });
    try {
      await endAgentRun(runId, CHAT_RUN_HOST);
      returnToRow();
      if (mounted.current) setPhase(IDLE);
    } catch (error) {
      console.warn("[agent-chat] chat was not ended", error);
      if (mounted.current) setPhase({ kind: "failed", message: apiErrorMessage(error) });
    }
  }

  function returnToRow(): void {
    const row = rowRef.current;
    if (row?.isConnected) row.focus({ preventScroll: true });
  }

  function keep(): void {
    setPhase(IDLE);
    returnToRow();
  }

  function confirm(event: MouseEvent<HTMLElement>): void {
    event.stopPropagation();
    rowRef.current = event.currentTarget.closest<HTMLElement>('[role="treeitem"]');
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
          title="Stops the chat's turn. The chat stays readable under Conversations."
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
    return (
      <span role="status" className="ml-2 flex shrink-0 items-center gap-1 text-xs text-text-muted">
        <span
          aria-hidden="true"
          className="size-2.5 border-2 border-text-muted border-t-transparent motion-safe:animate-spin"
        />
        Ending…
      </span>
    );
  }
  if (phase.kind === "failed") {
    return (
      <span
        role="alert"
        title={phase.message}
        onKeyDown={onKeyDown}
        className="ml-2 flex shrink-0 items-center gap-1 text-xs text-lifecycle-danger"
      >
        <span>
          <span aria-hidden="true">! </span>
          Not ended
          <span className="sr-only">: {phase.message}</span>
        </span>
        <button
          type="button"
          data-conversation-end
          aria-label={`Retry ending ${title}`}
          onClick={contained(() => void end())}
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
