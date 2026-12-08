import { useState, type MouseEvent } from "react";
import { retryAutomationAttempt } from "../status/retryAutomationAttempt";
import { useTaskAutomationAttempts } from "../status";
import { chatRefusalFor } from "../launch-refusal";
import { launchFailureMessage } from "../terminal";
import type { AutomationAttemptRecord } from "../status";
import { ChatRefusalChickletActions } from "./ChatRefusalChickletActions";

/** A chat refusal whose own ways out leave Retry out never offers it. */
function retryAllowed(attempt: AutomationAttemptRecord): boolean {
  if (!attempt.retryable) return false;
  const chat = chatRefusalFor(attempt.failure?.code, { detail: attempt.failure?.detail });
  return chat === null || chat.actions.includes("retry");
}

/** A known code reads as its sentence; anything else keeps the attempt's error. */
function failureText(attempt: AutomationAttemptRecord): string | null {
  const code = attempt.failure?.code;
  const reason = code ? launchFailureMessage(code) : null;
  return reason && reason !== code ? reason : attempt.error;
}

interface Props {
  issueId: string;
  descendantIds?: string[];
  className?: string;
}

export function AutomationFailureChicklet({
  issueId,
  descendantIds = [],
  className,
}: Props) {
  const attempts = useTaskAutomationAttempts(issueId, descendantIds);
  const [isRetrying, setIsRetrying] = useState(false);
  // 'Run in terminal' (or ending a chat run) in flight: Retry is held, or it
  // could start a chat run over the terminal agent being launched (S6 #6).
  const [actionBusy, setActionBusy] = useState(false);
  const [retryError, setRetryError] = useState<string | null>(null);
  const failed = attempts.filter((attempt) => attempt.status === "failed");
  if (failed.length === 0) return null;

  // The latest chat refusal, read from its detail (D-31); its ways out
  // replace a bare 'Fix required', and a live chat run no host can stop
  // offers ending it, never Retry.
  const chatFailed = [...failed].reverse().find((attempt) =>
    chatRefusalFor(attempt.failure?.code) !== null);
  const chat = chatFailed
    ? chatRefusalFor(chatFailed.failure?.code, { detail: chatFailed.failure?.detail })
    : null;
  const retryable = failed.filter(retryAllowed);
  const pending = attempts.filter((attempt) => attempt.status === "pending");
  const retryPending = isRetrying || pending.length > 0;
  const title = failed
    .map((attempt) =>
      attempt === chatFailed && chat ? chat.message : failureText(attempt))
    .filter(Boolean)
    .join("; ");
  const offerRetry = retryable.length > 0 || !chat;

  const retry = async (event: MouseEvent<HTMLButtonElement>) => {
    event.stopPropagation();
    if (retryPending || actionBusy || retryable.length === 0) return;
    setIsRetrying(true);
    setRetryError(null);
    try {
      await Promise.all(
        retryable.map((attempt) => retryAutomationAttempt(attempt.attempt_id)),
      );
    } catch (error) {
      setRetryError(error instanceof Error ? error.message : "Retry failed");
    } finally {
      setIsRetrying(false);
    }
  };

  return (
    <span
      className={`inline-flex shrink-0 items-center border border-red-500/60 bg-red-500/10 text-[10px] font-bold leading-4 text-red-600 ${className ?? ""}`}
      data-testid="automation-failure-chicklet"
      title={title || "Automated launch failed"}
    >
      <span className="px-1" aria-hidden="true">
        {retryPending ? `⟳${attempts.length}` : `!${failed.length}`}
      </span>
      {offerRetry ? (
        <button
          type="button"
          className="border-l border-red-500/40 px-1 hover:bg-red-500/15 disabled:cursor-wait"
          aria-label="Retry failed automated launch"
          disabled={retryPending || actionBusy || retryable.length === 0}
          onClick={(event) => void retry(event)}
        >
          {retryPending
            ? "Retrying…"
            : retryError
              ? "Retry failed"
              : retryable.length > 0
                ? "Retry"
                : "Fix required"}
        </button>
      ) : null}
      {chat && chatFailed ? (
        <ChatRefusalChickletActions
          refusal={chat}
          issueId={chatFailed.work_item_id}
          attemptId={chatFailed.attempt_id}
          held={retryPending}
          onBusyChange={setActionBusy}
        />
      ) : null}
    </span>
  );
}
