import { useAgentStatusSelection, useRunState } from "../agents/status";
import { LifecycleBadge, type TerminalPresentationState } from "../agents/terminal";
import type { ChatTab } from "./chatTabModel";

/** How an ended chat run reads on the lifecycle badge. */
export function endedChatState(endKind: string | null): TerminalPresentationState {
  if (endKind === "lost") return "lost";
  if (endKind === "failed") return "error";
  return "exited";
}

export const OUTSIDE_ACTIVITY_LABEL = "Active outside Ticketry";

/** A turn started on the chat host after the run ended; opening the chat clears it. */
export function OutsideActivityMark() {
  return (
    <span
      role="img"
      aria-label={OUTSIDE_ACTIVITY_LABEL}
      title={`${OUTSIDE_ACTIVITY_LABEL}: a turn started in T3 after this run ended`}
      data-chat-outside-activity
      className="ml-1 inline-block h-1.5 w-1.5 shrink-0 bg-focus-accent"
    />
  );
}

/**
 * The chat tab's badge: the run's live lifecycle, the way it ended, and the
 * outside-activity mark. An ended chat reads its end from its ticket row,
 * because the status stream no longer carries a run once it ends.
 */
export function ChatRunBadge({ chat }: { chat: ChatTab }) {
  const liveState = useRunState(chat.runId);
  const agent = useAgentStatusSelection(
    (holding) => holding.runs[chat.runId]?.agent ?? null,
  );
  const state = chat.ended ? endedChatState(chat.endKind) : liveState;
  return (
    <>
      {state ? <LifecycleBadge state={state} agent={agent} /> : null}
      {chat.outsideActivityAt ? <OutsideActivityMark /> : null}
    </>
  );
}
