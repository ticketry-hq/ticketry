import { useEffect } from "react";

import { usePhoneData, type PhoneConversation, type PhoneRun } from "../../data/phoneData";
import { useRemembered } from "../../navigation/screenMemory";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";

/** The run a ticket shows, or the one it showed last while this screen is open. */
export function useTicketAgent(ticketId: string): { run: PhoneRun | null; live: boolean } {
  const { board } = usePhoneShell();
  const live = board.runByTicket.get(ticketId) ?? null;
  const last = useLastSeen(`run:${ticketId}`, live && !isPendingRun(live) ? live : null);
  return { run: live ?? last, live: !!live };
}

/** A conversation, also after it left the list. Seeing it clears its mark. */
export function useConversationAgent(
  runId: string,
): { conversation: PhoneConversation | null; live: boolean } {
  const { board } = usePhoneShell();
  const listed = board.conversationById.get(runId) ?? null;
  const last = useLastSeen(`conversation:${runId}`, listed);
  useSeenHere(runId, !!listed?.outsideActivity && !listed.run.otherMac);
  return { conversation: listed ?? last, live: !!listed && !listed.ended };
}

/** What ends or is closed leaves the board; the one just read should not vanish from under the reader. */
export function useLastSeen<T>(key: string, now: T | null): T | null {
  const [last, setLast] = useRemembered<T | null>(`last-${key}`, null);
  useEffect(() => {
    if (now && now !== last) setLast(now);
  }, [now, last, setLast]);
  return last;
}

/** Opening a chat clears its mark. One the Mac refuses to clear stays, and is tried at the next opening. */
function useSeenHere(runId: string, marked: boolean): void {
  const { actions, connection } = usePhoneData();
  const live = connection.state === "live";
  useEffect(() => {
    if (marked && live) void actions.acknowledgeActivity({ runId });
  }, [actions, live, marked, runId]);
}
