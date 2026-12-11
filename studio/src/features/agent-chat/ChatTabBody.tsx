import { useEffect, useRef, useState } from "react";
import { studioRuntime } from "../../runtime";
import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { useChatEndpoint, threadForRun, threadUrl } from "./chatEndpoint";
import { ChatHostDownloadProgress } from "./ChatHostDownloadProgress";
import { ChatHostInstallAction } from "./ChatHostInstallAction";
import { checkChatHostFor, isAttachedLaunch, useChatHostInstall } from "./chatHostInstall";
import {
  retryChatHost,
  useChatHostCheckTimedOut,
  useChatHostStatus,
} from "./chatHostStatus";
import { ChatSkeleton } from "./ChatSkeleton";
import { ChatStateIcon } from "./ChatStateIcon";
import {
  chatTabStateView,
  effectiveChatTabState,
  hostedChatTabState,
  type ChatTabAction,
  type ChatTabState,
} from "./chatTabStates";
import { LiveStatusText } from "./LiveStatusText";
import { useChatOverlayOcclusion } from "./useChatOverlayOcclusion";
import { useChatViewPlacement } from "./useChatViewPlacement";
import { useChatViewState } from "./useChatViewState";
import { useChatServerAnswer } from "./server-mode/chatServerStore";
import { useInstallFocus } from "./useInstallFocus";
import { useOutsideActivityAcknowledgement } from "./useOutsideActivityAcknowledgement";
import { usePageVisible } from "./usePageVisible";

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
  install = null,
  actionFailed = false,
  canOpenRemote = false,
  remoteMac = null,
  onAction,
}: {
  state: ChatTabState;
  reason: string | null;
  stateKey: string;
  install?: ChatHostInstallStatus | null;
  actionFailed?: boolean;
  canOpenRemote?: boolean;
  remoteMac?: string | null;
  onAction: (kind: ChatTabAction) => void;
}) {
  const view = chatTabStateView(state, reason, { install, canOpenRemote, remoteMac });
  const delayedText = useDelayedText(stateKey, view.delayed);
  const text = view.message ?? delayedText;
  // The install's text ticks: its live regions hold only the stable part. The
  // regions stay mounted in every state, so a new state is read from a region
  // already on the page; only install failures use the alert region.
  const installing = state === "host-install";
  const line = useRef<HTMLParagraphElement>(null);
  const actions = useRef<HTMLDivElement>(null);
  const focus = useInstallFocus({
    stateKey: `${state}:${install?.state ?? ""}`,
    fallback: () => line.current,
    main: () => actions.current?.querySelector<HTMLElement>("button") ?? null,
  });
  return (
    <>
      {view.skeleton ? <ChatSkeleton /> : null}
      <div
        className={`absolute inset-0 flex items-center justify-center px-6 text-center ${
          view.skeleton ? "pointer-events-none" : "bg-pane-panel"
        }`}
      >
        <div
          ref={actions}
          onFocus={focus.onFocus}
          onBlur={focus.onBlur}
          onKeyDown={focus.onKeyDown}
          className={`flex max-w-md flex-col items-center gap-3 ${
            view.skeleton && text ? "pointer-events-auto border border-pane-border bg-pane-panel px-4 py-3" : ""
          }`}
        >
          {view.icon ? <ChatStateIcon kind={view.icon} /> : null}
          <p
            ref={line}
            tabIndex={-1}
            data-testid="agent-chat-state"
            data-state={state}
            className={`outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent ${text ? "text-sm text-text-primary" : "sr-only"}`}
          >
            <LiveStatusText
              text={text ?? (installing ? "" : view.announcement ?? "")}
              live={installing ? view.announcement : null}
              alert={installing && view.icon === "error"}
            />
          </p>
          {actionFailed ? (
            <p role="alert" className="text-sm text-lifecycle-danger">Couldn’t open the chat in T3 Code.</p>
          ) : null}
          {view.progress ? (
            <ChatHostDownloadProgress progress={view.progress} label="Chat host install progress" />
          ) : null}
          {view.action?.kind === "install" && view.action.command ? (
            <ChatHostInstallAction command={view.action.command} label={view.action.label} />
          ) : view.action ? (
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
 * A hosted chat shows the chat host's install state first, unless it is
 * installed or external, then the chat host's state. An ended hosted chat stays
 * live and readable here; its tab and row carry the end. Opening a hosted chat
 * clears its outside-activity mark; a keyboard preview neither clears it nor
 * takes the keyboard.
 */
export function ChatTabBody({
  runId,
  selected,
  hosted = false,
  preview = false,
  outsideActivityAt = null,
  remoteMacName,
}: {
  runId: string;
  /** This chat is the selected tab of the active workspace. */
  selected: boolean;
  /** A run on the chat host, rather than a terminal run's development thread. */
  hosted?: boolean;
  /** Reached by a keyboard row move: shown, not opened. */
  preview?: boolean;
  /** A hosted chat's outside-activity mark, from its ticket row. */
  outsideActivityAt?: string | null;
  remoteMacName?: string;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const chat = studioRuntime().agentChat;
  const remoteViews = remoteMacName ? chat?.remoteViews : undefined;
  const views = remoteMacName ? remoteViews : chat?.views;
  const [openFailedAt, setOpenFailedAt] = useState<number | null>(null);
  const endpoint = useChatEndpoint();
  const host = useChatHostStatus();
  const checkTimedOut = useChatHostCheckTimedOut();
  const install = useChatHostInstall();
  const devices = useChatServerAnswer()?.environments;
  const pageVisible = usePageVisible();
  const threadId = threadForRun(endpoint, runId);
  const { reopen } = useChatViewPlacement({
    runId, selected, hostRef, views, takeFocus: !preview,
  });
  useOutsideActivityAcknowledgement({
    runId,
    outsideActivityAt: hosted ? outsideActivityAt : null,
    opened: hosted && !remoteMacName && selected && pageVisible && !preview,
  });
  const overlayOpen = useChatOverlayOcclusion({ hostRef, selected, views });
  const status = useChatViewState(runId);
  const viewState = effectiveChatTabState(status.state, overlayOpen);
  // Multiple devices report readiness per run through the native view.
  // The legacy global status can belong to a different device.
  const hostedState = hosted && !remoteMacName && !devices
    ? hostedChatTabState(host, viewState, { checkTimedOut, install })
    : null;
  const state = hostedState?.state ?? viewState;
  const incompatibleRemote = state === "remote-version-mismatch" || state === "remote-version-mismatch-no-external";
  const reason = incompatibleRemote ? remoteMacName ?? null : hostedState?.reason ?? status.reason;
  const onAction = (kind: ChatTabAction) => {
    if (kind === "open-remote-t3") {
      if (remoteViews?.openInT3) {
        setOpenFailedAt(null);
        void remoteViews.openInT3(runId).catch(() => setOpenFailedAt(status.selection));
      }
      return;
    }

    if (hosted && devices && (kind === "retry-host" || kind === "check-host")) reopen();
    else if (kind === "retry-host") void retryChatHost();
    else if (kind === "check-host") {
      void checkChatHostFor(install);
      // An attached host that is Ready while the view could not reach it: the view opens again.
      if (hosted && isAttachedLaunch(install) && host.state === "ready") reopen();
    } else if (kind !== "install") reopen();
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
          install={hosted && !remoteMacName && !devices ? install : null}
          actionFailed={state === "remote-version-mismatch" && openFailedAt === status.selection}
          canOpenRemote={Boolean(remoteViews?.openInT3)}
          remoteMac={remoteMacName ?? null}
          onAction={onAction}
        />
      )}
    </div>
  );
}
