import { useId, useLayoutEffect, useRef, useState } from "react";
import { studioRuntime } from "../../../../runtime";
import type { T3WorktreePreview } from "../../../../runtime/t3WorktreeAdoption";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { IconAlertTriangle } from "../../../../shared/ui/icons";
import { ModalSurface } from "../../../../shared/ui/ModalSurface";
import {
  SETTINGS_FIELD_CLASS,
  SettingsStatusLine,
  settingsButtonClass,
} from "../../../../shared/ui/SettingsPrimitives";
import { newOperationId } from "../internal/operationId";
import { writeWorktreeStatus } from "../internal/writeWorktreeStatus";
import { refreshDeclaredReads } from "../../../../shared/apollo/declaredMutation/postWriteRefresh";
import { WorktreeStatusDocument } from "../generated/worktreeStatus.documents";

export interface T3WorktreeLinkPayload {
  taskId: string;
  action: "adopt" | "unlink";
  onWorktreeChanged: () => void;
}

type Phase = "checking" | "adopting" | "unlinking";
const pendingCopy: Record<Phase, string> = {
  checking: "Checking chat…",
  adopting: "Adopting worktree…",
  unlinking: "Unlinking worktree…",
};

function failureCopy(cause: unknown, fallback: string): string {
  const message = typeof cause === "string" ? cause : cause instanceof Error ? cause.message : "";
  return message.trim() || fallback;
}

export function T3WorktreeLinkDialog({ payload, onClose }: {
  payload: T3WorktreeLinkPayload;
  onClose: () => void;
}) {
  const { taskId, action, onWorktreeChanged } = payload;
  const runtime = studioRuntime().t3WorktreeAdoption;
  const unlinking = action === "unlink";
  const title = unlinking ? "Unlink worktree" : "Adopt from T3 Code";
  const helpId = useId();
  const chatRef = useRef<HTMLInputElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const previewRef = useRef<HTMLDivElement>(null);
  const pendingRef = useRef<HTMLDivElement>(null);
  const retryRef = useRef<HTMLButtonElement>(null);
  const inFlight = useRef<Phase | null>(null);
  const operationId = useRef<string | null>(null);
  const [chat, setChat] = useState("");
  const [preview, setPreview] = useState<T3WorktreePreview | null>(null);
  const [phase, setPhase] = useState<Phase | null>(null);
  const [failure, setFailure] = useState<{ phase: Phase; message: string } | null>(null);
  const committing = phase === "adopting" || phase === "unlinking";
  const checkFailed = failure?.phase === "checking";
  const writeFailed = failure !== null && !checkFailed;

  useLayoutEffect(() => {
    if (phase) pendingRef.current?.focus();
    else if (failure) retryRef.current?.focus();
    else if (preview) previewRef.current?.focus();
  }, [phase, failure, preview]);

  // Closing during a read invalidates its result. Writes finish against the
  // captured ticket even if the dialog is covered by another Studio overlay.
  useLayoutEffect(() => () => {
    if (inFlight.current === "checking") inFlight.current = null;
  }, []);

  function close() {
    if (inFlight.current === "adopting" || inFlight.current === "unlinking") return;
    inFlight.current = null;
    onClose();
  }

  async function check() {
    const selectedChat = chat.trim();
    if (!runtime || inFlight.current || !selectedChat) return;
    inFlight.current = "checking";
    setPhase("checking");
    setFailure(null);
    try {
      const checked = await runtime.preview({ taskId, chat: selectedChat });
      if (inFlight.current !== "checking") return;
      if (preview?.checkoutPath !== checked.checkoutPath || preview.branch !== checked.branch || preview.head !== checked.head) {
        operationId.current = null;
      }
      setPreview(checked);
    } catch (cause) {
      if (inFlight.current !== "checking") return;
      setPreview(null);
      setFailure({ phase: "checking", message: failureCopy(cause, "Ticketry could not check this T3 Code chat.") });
    } finally {
      if (inFlight.current === "checking") {
        inFlight.current = null;
        setPhase(null);
      }
    }
  }

  async function commit() {
    if (!runtime || inFlight.current || (!unlinking && !preview)) return;
    const nextPhase = unlinking ? "unlinking" : "adopting";
    inFlight.current = nextPhase;
    setPhase(nextPhase);
    setFailure(null);
    const client = studioApolloClient();
    const operation = { taskId, operationId: operationId.current ??= newOperationId() };
    try {
      const status = preview ? await runtime.adopt({
        ...operation,
        chat: chat.trim(),
        expectedCheckoutPath: preview.checkoutPath,
        expectedBranch: preview.branch,
        expectedHead: preview.head,
      }) : await runtime.unlink(operation);
      writeWorktreeStatus(client, taskId, status);
      // Supersede status reads that were already in flight before the write.
      void refreshDeclaredReads(client, [{ query: WorktreeStatusDocument, variables: { taskId } }]).catch(() => {});
      onClose();
      onWorktreeChanged();
    } catch (cause) {
      setFailure({ phase: nextPhase, message: failureCopy(cause, `Ticketry could not ${action} the worktree.`) });
    } finally {
      inFlight.current = null;
      setPhase(null);
    }
  }

  return (
    <ModalSurface title={title} width="w-[min(32rem,calc(100vw-2rem))]"
      onClose={close} closeDisabled={committing} initialFocusRef={unlinking ? cancelRef : chatRef}>
      <form className="space-y-3 text-sm" onSubmit={(event) => {
        event.preventDefault();
        if (!unlinking && (!preview || failure)) void check();
      }}>
        {unlinking ? (
          <p>Unlink this worktree from the ticket? The branch and files stay on this Mac.</p>
        ) : (
          <>
            <p id={helpId}>Link the chat’s existing local checkout to this ticket.</p>
            <label className="grid gap-1">
              T3 Code link or thread ID
              <input ref={chatRef} value={chat} className={SETTINGS_FIELD_CLASS}
                aria-describedby={helpId} readOnly={phase !== null} autoComplete="off" spellCheck={false}
                onChange={(event) => {
                  setChat(event.target.value);
                  setPreview(null);
                  setFailure(null);
                  operationId.current = null;
                }} />
            </label>
            {preview && phase !== "checking" && (
              <div ref={previewRef} tabIndex={-1} aria-label="Checked chat" className="border border-pane-border p-3">
                <dl className="grid gap-y-1">
                  <dt className="text-text-muted">Chat</dt>
                  <dd className="break-words">{preview.chatTitle}</dd>
                  <dt className="text-text-muted">Local checkout</dt>
                  <dd className="break-all font-mono">{preview.checkoutPath}</dd>
                  <dt className="text-text-muted">Verified branch</dt>
                  <dd className="break-all font-mono">{preview.branch}</dd>
                </dl>
              </div>
            )}
          </>
        )}
        {phase && <div ref={pendingRef} tabIndex={0}><SettingsStatusLine tone="attention">{pendingCopy[phase]}</SettingsStatusLine></div>}
        {failure && (
          <SettingsStatusLine tone="danger" className="flex items-start gap-2 break-words [overflow-wrap:anywhere]">
            <IconAlertTriangle size={16} className="mt-0.5 shrink-0" aria-hidden="true" />
            <span>{failure.message}</span>
          </SettingsStatusLine>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          <button ref={cancelRef} type="button" disabled={committing} onClick={close} className={settingsButtonClass("secondary")}>Cancel</button>
          {!unlinking && (!preview || failure) && (
            <button ref={checkFailed ? retryRef : undefined} type="submit" disabled={!chat.trim() || phase !== null}
              className={settingsButtonClass(preview ? "secondary" : "primary")}>
              {checkFailed ? "Retry check" : preview ? "Check again" : "Check chat"}
            </button>
          )}
          {(unlinking || preview) && (
            <button ref={writeFailed ? retryRef : undefined} type="button" disabled={phase !== null}
              onClick={() => { void commit(); }} className={settingsButtonClass("primary")}>
              {unlinking ? (writeFailed ? "Retry unlink" : "Unlink") : (writeFailed ? "Retry adoption" : "Adopt")}
            </button>
          )}
        </div>
      </form>
    </ModalSurface>
  );
}
