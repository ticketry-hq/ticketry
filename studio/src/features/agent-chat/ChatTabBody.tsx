import { useEffect, useRef, useState } from "react";
import { studioRuntime } from "../../runtime";
import { useChatEndpoint, threadForRun, threadUrl } from "./chatEndpoint";
import { retryChatHost, useChatHostStatus } from "./chatHostStatus";
import { ChatSkeleton } from "./ChatSkeleton";
import { ChatStateIcon } from "./ChatStateIcon";
import {
  chatTabStateView,
  effectiveChatTabState,
  hostedChatTabState,
  type ChatTabAction,
  type ChatTabState,
} from "./chatTabStates";
import { useChatOverlayOcclusion } from "./useChatOverlayOcclusion";
import { useChatViewPlacement } from "./useChatViewPlacement";
import { useChatViewState } from "./useChatViewState";

/** Shows `text` once `state` has lasted `afterMs`; resets when state changes. */
function useDelayedText(
  key: string,
  delayed: { afterMs: number; text: string } | null,
): string | null {
  const [shownFor, setShownFor] = useState<string | null>(null);
  useEffect(() => {
    setShownFor(null);
    if (!delayed) return;
    const timer = window.setTimeout(() => setShownFor(key), delayed.afterMs);
    return () => window.clearTimeout(timer);
  }, [delayed, key]);
  return delayed && shownFor === key ? delayed.text : null;
}

function ChatStatePanel({
  state,
  reason,
  stateKey,
  onAction,
}: {
  state: ChatTabState;
  reason: string | null;
  stateKey: string;
  onAction: (kind: ChatTabAction) => void;
}) {
  const view = chatTabStateView(state, reason);
  const delayedText = useDelayedText(stateKey, view.delayed);
  const text = view.message ?? delayedText;
  return (
    <>
      {view.skeleton ? <ChatSkeleton /> : null}
      <div
        className={`absolute inset-0 flex items-center justify-center px-6 text-center ${
          view.skeleton ? "pointer-events-none" : "bg-pane-panel"
        }`}
      >
        <div
          className={`flex max-w-md flex-col items-center gap-3 ${
            view.skeleton && text ? "pointer-events-auto border border-pane-border bg-pane-panel px-4 py-3" : ""
          }`}
        >
          {view.icon ? <ChatStateIcon kind={view.icon} /> : null}
          <p
            role="status"
            data-testid="agent-chat-state"
            data-state={state}
            className={text ? "text-sm text-text-primary" : "sr-only"}
          >
            {text ?? view.announcement ?? ""}
          </p>
          {view.action ? (
            <button
              type="button"
              onClick={() => onAction(view.action!.kind)}
              className="border border-pane-border px-3 py-1 text-sm text-text-primary hover:bg-pane-title focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent"
            >
              {view.action.label}
            </button>
          ) : null}
        </div>
      </div>
    </>
  );
}

function BrowserChatLink({ href }: { href: string }) {
  return (
    <div className="absolute inset-0 flex items-center justify-center bg-pane-panel px-6 text-center">
      <p role="status" data-testid="agent-chat-state" data-state="browser-development" className="text-sm text-text-primary">
        {chatTabStateView("browser-development").message}.{" "}
        <a
          href={href}
          target="_blank"
          rel="noopener noreferrer"
          className="text-focus-accent underline"
        >
          Open this chat
        </a>
      </p>
    </div>
  );
}

/**
 * The chat tab's body. On desktop the T3 chat page is a native child web view
 * placed over this element; Ticketry draws only the skeleton, state text and
 * recovery buttons. In browser development a development chat links to its
 * thread; a hosted chat needs the desktop app.
 *
 * A hosted chat shows the chat host's state first. An ended hosted chat stays
 * live and readable here; its tab and row carry the end.
 */
export function ChatTabBody({
  runId,
  selected,
  hosted = false,
}: {
  runId: string;
  /** This chat is the selected tab of the active workspace. */
  selected: boolean;
  /** A run on the chat host, rather than a terminal run's development thread. */
  hosted?: boolean;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const views = studioRuntime().agentChat?.views;
  const endpoint = useChatEndpoint();
  const host = useChatHostStatus();
  const threadId = threadForRun(endpoint, runId);
  const { reopen } = useChatViewPlacement({ runId, selected, hostRef, views });
  const overlayOpen = useChatOverlayOcclusion({ hostRef, selected, views });
  const status = useChatViewState(runId);
  const viewState = effectiveChatTabState(status.state, overlayOpen);
  const hostedState = hosted ? hostedChatTabState(host, viewState) : null;
  const state = hostedState?.state ?? viewState;
  const reason = hostedState?.reason ?? status.reason;
  const onAction = (kind: ChatTabAction) => {
    if (kind === "retry-host") void retryChatHost();
    else reopen();
  };
  return (
    <div
      ref={hostRef}
      data-testid="agent-chat-body"
      data-run-id={runId}
      className="absolute inset-0"
    >
      {!views ? (
        hosted ? (
          <ChatStatePanel
            state="browser-hosted"
            reason={null}
            stateKey="browser-hosted"
            onAction={onAction}
          />
        ) : endpoint && threadId ? (
          <BrowserChatLink href={threadUrl(endpoint, threadId)} />
        ) : null
      ) : state === "live" ? null : (
        <ChatStatePanel
          state={state}
          reason={reason}
          stateKey={`${status.selection}:${state}`}
          onAction={onAction}
        />
      )}
    </div>
  );
}
