import { useEffect, useRef } from "react";
import { chatMayHaveStartedMessage } from "./composerLaunchNotices";
import type { ComposerChatLaunch } from "./conversationComposerStore";

export const CHAT_START_TIMED_OUT =
  "The chat host has not answered in 30 seconds. The chat may still start: this composer closes if it does, or shows why not.";

/**
 * What happened to a chat start that did not open a chat: the refusal (with
 * "Start in a terminal instead" when a terminal can stand in), a failure that
 * may have come after the chat was made (no terminal offer: that could start
 * a second agent), or the timeout. It takes focus when it appears so the
 * reason is read first.
 */
export function ComposerLaunchNotice({
  launch,
  onStartInTerminal,
}: {
  launch: ComposerChatLaunch;
  onStartInTerminal: () => void;
}) {
  const notice = useRef<HTMLDivElement>(null);
  const shown =
    launch.kind === "refused" || launch.kind === "unconfirmed" || launch.kind === "timed_out";

  useEffect(() => {
    if (shown) notice.current?.focus({ preventScroll: true });
  }, [launch, shown]);

  if (launch.kind === "refused") {
    return (
      <div
        ref={notice}
        role="alert"
        tabIndex={-1}
        data-conversation-launch-refusal
        className="mx-2 mb-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 border-l-2 border-l-lifecycle-danger bg-lifecycle-danger/10 px-2 py-1 text-xs text-lifecycle-danger outline-none focus-visible:ring-1 focus-visible:ring-focus-accent"
      >
        <span className="min-w-0">
          <span aria-hidden="true">! </span>
          {launch.refusal.message}
        </span>
        {launch.refusal.offerTerminal ? (
          <button
            type="button"
            onClick={onStartInTerminal}
            className="border border-focus-accent px-2 text-xs text-focus-accent hover:bg-pane-title focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent"
          >
            Start in a terminal instead
          </button>
        ) : null}
      </div>
    );
  }
  if (launch.kind === "unconfirmed") {
    return (
      <div
        ref={notice}
        role="status"
        tabIndex={-1}
        data-conversation-launch-unconfirmed
        className="mx-2 mb-1.5 border-l-2 border-l-lifecycle-attention bg-lifecycle-attention/10 px-2 py-1 text-xs text-lifecycle-attention outline-none focus-visible:ring-1 focus-visible:ring-focus-accent"
      >
        <span aria-hidden="true">! </span>
        {chatMayHaveStartedMessage(launch.message)}
      </div>
    );
  }
  if (launch.kind === "timed_out") {
    return (
      <div
        ref={notice}
        role="status"
        tabIndex={-1}
        className="mx-2 mb-1.5 border-l-2 border-l-lifecycle-attention bg-lifecycle-attention/10 px-2 py-1 text-xs text-lifecycle-attention outline-none focus-visible:ring-1 focus-visible:ring-focus-accent"
      >
        {CHAT_START_TIMED_OUT}
      </div>
    );
  }
  return null;
}
