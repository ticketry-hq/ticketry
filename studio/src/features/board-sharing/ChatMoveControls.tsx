import { useRef, useState } from "react";
import { createPortal } from "react-dom";
import { studioRuntime } from "../../runtime";
import type { ChatMoveRuntime, ChatMoveTarget } from "../../runtime/moveChat";
import { toast } from "../../state/clientStore";
import { ModalSurface } from "../../shared/ui/ModalSurface";
import { SettingsStatusLine, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { RequiredModuleFolder } from "./RequiredModuleFolder";
import { launchLocalMoveConflict } from "./launchLocalMoveConflict";
import { useChatMoveTargets } from "./chatMoveTargets";
import { readMoveFeedback, useMoveFeedback, writeMoveFeedback, type MoveAttempt } from "./chatMoveFeedback";

const SOURCE_STILL_RUNNING = "The new chat started. The original chat is still running.";

export function ChatMoveControls({
  runId, moduleId, runtime, ended = false,
}: {
  runId: string;
  moduleId: string;
  runtime: ChatMoveRuntime;
  ended?: boolean;
}) {
  const feedback = useMoveFeedback(runId);
  const targets = useChatMoveTargets(runId, runtime, !ended && feedback?.kind !== "moved");
  const [confirming, setConfirming] = useState<ChatMoveTarget | null>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const [preparing, setPreparing] = useState<ChatMoveTarget | null>(null);
  const moving = feedback?.kind === "moving";
  const [resolving, setResolving] = useState(false);
  const localChatServer = studioRuntime().agentChat?.server;

  async function move(attempt: MoveAttempt) {
    const current = readMoveFeedback(runId);
    if (current?.kind === "moved" || current?.kind === "moving") return;
    setPreparing(null);
    writeMoveFeedback(runId, { kind: "moving", attempt });
    try {
      const outcome = await runtime.move(attempt.request);
      switch (outcome.kind) {
        case "moved":
          writeMoveFeedback(runId, { kind: "moved", attempt, outcome });
          if (outcome.sourceRetired === false) toast.warning(SOURCE_STILL_RUNNING);
          break;
        case "refused":
          writeMoveFeedback(runId, {
            kind: "refused", message: outcome.reason, codeCopied: outcome.codeCopied ?? false,
            retrySameOperation: outcome.retrySameOperation ?? true, attempt,
          });
          break;
        case "checkout_blocked":
          writeMoveFeedback(runId, { kind: "pending", attempt, checkoutBlock: outcome.reason });
          break;
        case "pending":
          writeMoveFeedback(runId, { kind: "pending", attempt });
          break;
        case "conflict":
          writeMoveFeedback(runId, {
            kind: "conflict",
            prompt: `Review the ticket's worktree changes on ${outcome.sourceMacName} and ${outcome.destinationMacName}. Preserve both sides and explain the proposed resolution before changing either side.`,
          });
          break;
      }
    } catch {
      writeMoveFeedback(runId, { kind: "pending", attempt });
    }
  }

  function startMove(target: ChatMoveTarget) {
    const current = readMoveFeedback(runId);
    const prior = current?.kind === "refused" && current.retrySameOperation &&
      current.attempt.request.destinationMacId === target.macId
      ? current.attempt
      : null;
    void move(prior ?? {
      request: { operationId: crypto.randomUUID(), runId, destinationMacId: target.macId },
      destinationName: target.name,
      destinationHere: target.here,
    });
  }

  function confirmMove(target: ChatMoveTarget) {
    setConfirming(null);
    if (target.availability.kind === "needs-folder") {
      writeMoveFeedback(runId, null);
      setPreparing(target);
    } else {
      startMove(target);
    }
  }

  async function resolveConflict(prompt: string) {
    if (resolving || (!runtime.startConflictResolution && !localChatServer)) return;
    setResolving(true);
    try {
      if (runtime.startConflictResolution) await runtime.startConflictResolution(runId, prompt);
      else if (localChatServer) {
        const outcome = await launchLocalMoveConflict(localChatServer, runId, prompt);
        if (readMoveFeedback(runId) === feedback && outcome.kind !== "launched") {
          writeMoveFeedback(runId, {
            kind: "conflict", prompt,
            resolutionError: outcome.kind === "refused"
              ? outcome.refusal.message
              : "The chat start could not be confirmed. Check Conversations for the resolution chat.",
            resolutionUnconfirmed: outcome.kind === "unconfirmed",
          });
          return;
        }
      }
      if (readMoveFeedback(runId) === feedback) writeMoveFeedback(runId, null);
    } catch {
      if (readMoveFeedback(runId) === feedback) {
        writeMoveFeedback(runId, { kind: "conflict", prompt, resolutionError: "The conflict-resolution chat could not start. Try again." });
      }
    } finally {
      setResolving(false);
    }
  }

  if (targets.length === 0 && !feedback && !preparing && !confirming) return null;

  return (
    <div className="min-w-0 flex-1 space-y-2">
      {!ended && feedback?.kind !== "moved" && targets.length > 0 && <div className="flex flex-wrap items-center gap-2">
        {targets.map((target) => {
          const label = target.here ? "Move here" : `Send to ${target.name}`;
          const requestingFolder = target.availability.kind === "needs-folder";
          if (requestingFolder && (!target.here || !studioRuntime().prepareBoardModuleFolder)) return null;
          const reason = target.availability.kind === "unavailable" ? target.availability.reason : undefined;
          return (
            <span key={target.macId} className="inline-flex items-center gap-2">
              <button
                type="button"
                className={settingsButtonClass("secondary")}
                disabled={Boolean(reason) || moving || resolving || preparing !== null || feedback?.kind === "pending"}
                onClick={() => {
                  const retry = feedback?.kind === "refused" && feedback.retrySameOperation &&
                    feedback.attempt.request.destinationMacId === target.macId;
                  if (retry) startMove(target);
                  else setConfirming(target);
                }}
              >{label}</button>
              {reason && <span className="text-xs text-text-muted">{reason}</span>}
            </span>
          );
        })}
      </div>}
      {confirming && createPortal(
        <ModalSurface title={`Move chat to ${confirming.name}?`} onClose={() => setConfirming(null)} initialFocusRef={cancelRef}>
          <p className="mb-4 text-sm">
            Move brings the ticket’s worktree changes to {confirming.name} and starts a fresh chat there with a link to the original.
            The original chat stops and remains readable.
          </p>
          <div className="flex flex-wrap justify-end gap-2">
            <button ref={cancelRef} type="button" className={settingsButtonClass("secondary")} onClick={() => setConfirming(null)}>Cancel</button>
            <button type="button" className={settingsButtonClass("primary")} onClick={() => confirmMove(confirming)}>
              {confirming.availability.kind === "needs-folder" ? "Choose folder" : "Move chat"}
            </button>
          </div>
        </ModalSurface>,
        document.body,
      )}
      {preparing?.availability.kind === "needs-folder" && (
        <RequiredModuleFolder
          moduleId={moduleId}
          repository={preparing.availability.repository}
          intent="move"
          onReady={() => startMove(preparing)}
          onCancel={() => setPreparing(null)}
        />
      )}
      {moving && <SettingsStatusLine tone="attention">Moving code and starting a fresh chat…</SettingsStatusLine>}
      {feedback?.kind === "moved" && (feedback.outcome.sourceRetired === false
        ? <SettingsStatusLine tone="attention" aria-live="off">{SOURCE_STILL_RUNNING}</SettingsStatusLine>
        : <SettingsStatusLine tone="success">Fresh chat started on {feedback.attempt.destinationName}.</SettingsStatusLine>
      )}
      {feedback?.kind === "pending" && (
        <SettingsStatusLine tone={feedback.checkoutBlock ? "danger" : "attention"}>
          <p>{feedback.checkoutBlock ?? "Move outcome pending. Retry to check the same move."}</p>
          <button type="button" className={settingsButtonClass("secondary")} onClick={() => void move(feedback.attempt)}>
            Retry Move
          </button>
        </SettingsStatusLine>
      )}
      {feedback?.kind === "refused" && (
        <SettingsStatusLine tone="danger">
          <p>
            {feedback.codeCopied && <>Code reached {feedback.attempt.destinationName}. </>}
            {feedback.message}{!ended && " The chat is still running on its original Mac."}
            {!ended && !feedback.retrySameOperation && " Choose the destination again to start a new Move."}
          </p>
          {feedback.codeCopied && feedback.retrySameOperation && (
            <button type="button" className={settingsButtonClass("secondary")} onClick={() => void move(feedback.attempt)}>
              Retry Move
            </button>
          )}
        </SettingsStatusLine>
      )}
      {feedback?.kind === "conflict" && (
        <SettingsStatusLine tone="danger">
          <p>
            Both Macs changed the worktree. Move left both worktrees as they were.
            {!ended && " The chat is still running on its original Mac."}
          </p>
          {feedback.resolutionError && <p>{feedback.resolutionError}</p>}
          {(runtime.startConflictResolution || localChatServer) && (
            <button
              type="button"
              disabled={resolving || feedback.resolutionUnconfirmed}
              className={settingsButtonClass("secondary")}
              onClick={() => void resolveConflict(feedback.prompt)}
            >
              {resolving ? "Starting chat…" : "Start a local chat to resolve"}
            </button>
          )}
        </SettingsStatusLine>
      )}
    </div>
  );
}
