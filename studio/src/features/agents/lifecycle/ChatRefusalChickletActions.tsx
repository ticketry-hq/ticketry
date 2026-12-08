import { useEffect, useRef, useState, type MouseEvent } from "react";
import {
  END_PREVIOUS_CHAT_RUN,
  endPreviousChatRun,
  toastLaunchRefusal,
  type ChatRefusal,
} from "../launch-refusal";
import { launchDefaultAgent } from "../terminal";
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

async function runInTerminal(issueId: string): Promise<void> {
  try {
    await launchDefaultAgent(issueId, undefined, "terminal");
    toast.success("Agent run started.");
  } catch (error) {
    toastLaunchRefusal("Agent run could not be started", error, issueId, {
      retry: () => void runInTerminal(issueId),
      runInTerminal: () => void runInTerminal(issueId),
    });
  }
}

/**
 * The launch-failure chicklet's ways out of a chat refusal besides Retry:
 * 'Run in terminal' for the item whose attempt failed, or, for a live chat
 * run no host can stop, 'End previous chat run' (asks first: 'End chat' /
 * 'Keep'). Never both: the incumbent refusal offers ending only.
 */
export function ChatRefusalChickletActions({
  refusal,
  issueId,
}: {
  refusal: ChatRefusal;
  issueId: string;
}) {
  const [phase, setPhase] = useState<"idle" | "confirming" | "busy">("idle");
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (phase === "confirming") confirmRef.current?.focus({ preventScroll: true });
  }, [phase]);

  async function settle(work: Promise<void>): Promise<void> {
    setPhase("busy");
    try {
      await work;
    } finally {
      setPhase("idle");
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
            onClick={contained(() => void settle(endPreviousChatRun(previousRunId)))}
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
        disabled={phase === "busy"}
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
      disabled={phase === "busy"}
      aria-busy={phase === "busy"}
      onClick={contained(() => void settle(runInTerminal(issueId)))}
    >
      {phase === "busy" ? "Starting…" : "Run in terminal"}
    </button>
  );
}
