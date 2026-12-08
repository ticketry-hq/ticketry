import { useEffect, useRef, useState, type MouseEvent } from "react";
import {
  END_PREVIOUS_CHAT_RUN,
  endPreviousChatRun,
  toastLaunchRefusal,
  type ChatRefusal,
} from "../launch-refusal";
import { launchDefaultAgent } from "../terminal";
import { dismissAutomationAttempt } from "../status/dismissAutomationAttempt";
import { toast } from "../../../state/clientStore";

const BUTTON_CLASS =
  "border-l border-red-500/40 px-1 hover:bg-red-500/15 disabled:cursor-wait focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent";

/** Keeps a press inside the chicklet from also selecting the row under it. */
function contained(handler: () => void) {
  return (event: MouseEvent) => {
    event.stopPropagation();
    handler();
  };
}

export const FAILED_LAUNCH_ALREADY_RETRIED =
  "The failed launch was already retried, so it was not cleared; that retry may replace this run.";

/**
 * Runs the item in a terminal and, once that launch is accepted, dismisses
 * the failed attempt: the chicklet leaves, and its Retry can no longer start
 * a chat run that would replace the terminal agent (S5 review p3s5 #2). A
 * lineage retried meanwhile (another window) is not dismissed; the person is
 * told instead (S6 review #6).
 */
async function runInTerminal(issueId: string, attemptId: string): Promise<void> {
  try {
    await launchDefaultAgent(issueId, undefined, "terminal");
  } catch (error) {
    toastLaunchRefusal("Agent run could not be started", error, issueId, {
      retry: () => void runInTerminal(issueId, attemptId),
      runInTerminal: () => void runInTerminal(issueId, attemptId),
    }, { host: "terminal" });
    return;
  }
  toast.success("Agent run started.");
  try {
    if (await dismissAutomationAttempt(attemptId) === false) {
      toast.warning(FAILED_LAUNCH_ALREADY_RETRIED);
    }
  } catch {
    toast.error(
      "Agent run started, but the failed launch could not be cleared; its Retry would replace this run.",
    );
  }
}

/**
 * The launch-failure chicklet's ways out of a chat refusal besides Retry:
 * 'Run in terminal' for the item whose attempt failed, or, for a live chat
 * run no host can stop, 'End previous chat run' (asks first: 'End chat' /
 * 'Keep'). Never both: the incumbent refusal offers ending only. The
 * chicklet holds its Retry while one of these is in flight (`onBusyChange`)
 * and holds these while its Retry is (`held`).
 */
export function ChatRefusalChickletActions({
  refusal,
  issueId,
  attemptId,
  held = false,
  onBusyChange,
}: {
  refusal: ChatRefusal;
  issueId: string;
  /** The failed attempt 'Run in terminal' settles once its launch is accepted. */
  attemptId: string;
  /** The chicklet's Retry is in flight: nothing here starts. */
  held?: boolean;
  onBusyChange?: (busy: boolean) => void;
}) {
  const [phase, setPhase] = useState<"idle" | "confirming" | "busy">("idle");
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (phase === "confirming") confirmRef.current?.focus({ preventScroll: true });
  }, [phase]);

  async function settle(start: () => Promise<void>): Promise<void> {
    if (held) return;
    setPhase("busy");
    onBusyChange?.(true);
    try {
      await start();
    } finally {
      setPhase("idle");
      onBusyChange?.(false);
    }
  }

  const previousRunId = refusal.previousRunId;
  if (refusal.actions.includes("end_previous_run") && previousRunId) {
    if (phase === "confirming") {
      return (
        <>
          <button
            ref={confirmRef}
            type="button"
            className={`${BUTTON_CLASS} text-lifecycle-danger`}
            onClick={contained(() => void settle(() => endPreviousChatRun(previousRunId)))}
          >
            End chat
          </button>
          <button
            type="button"
            className={BUTTON_CLASS}
            onClick={contained(() => setPhase("idle"))}
            onKeyDown={(event) => {
              if (event.key === "Escape") setPhase("idle");
            }}
          >
            Keep
          </button>
        </>
      );
    }
    return (
      <button
        type="button"
        className={BUTTON_CLASS}
        disabled={phase === "busy" || held}
        onClick={contained(() => setPhase("confirming"))}
      >
        {phase === "busy" ? "Ending…" : END_PREVIOUS_CHAT_RUN}
      </button>
    );
  }
  if (!refusal.actions.includes("run_in_terminal")) return null;
  return (
    <button
      type="button"
      className={BUTTON_CLASS}
      disabled={phase === "busy" || held}
      aria-busy={phase === "busy"}
      onClick={contained(() => void settle(() => runInTerminal(issueId, attemptId)))}
    >
      {phase === "busy" ? "Starting…" : "Run in terminal"}
    </button>
  );
}
