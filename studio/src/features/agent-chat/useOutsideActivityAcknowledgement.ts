import { useEffect } from "react";
import { acknowledgeChatOutsideActivity } from "../agents/terminal";

/** Marks already sent, keyed by run and mark time; the tab body remounts per selection. */
const sent = new Set<string>();

/**
 * The one place a hosted chat's "Active outside Ticketry" mark is cleared:
 * once per (run, mark time), while the chat is opened in front of the person.
 * Every way of opening it counts (a row click, the tab, the focus-run action,
 * a restored chat, a mark that arrives while it is open); a keyboard row move
 * that only passes over it does not. A failed write is forgotten so the next
 * showing tries again.
 */
export function useOutsideActivityAcknowledgement({
  runId,
  outsideActivityAt,
  opened,
}: {
  runId: string;
  outsideActivityAt: string | null;
  /** A hosted chat, its tab selected in a shown workspace, not merely previewed. */
  opened: boolean;
}): void {
  useEffect(() => {
    if (!opened || !outsideActivityAt) return;
    const key = `${runId}\u0000${outsideActivityAt}`;
    if (sent.has(key)) return;
    sent.add(key);
    void acknowledgeChatOutsideActivity(runId).catch((error: unknown) => {
      sent.delete(key);
      console.warn("[agent-chat] outside activity not acknowledged", error);
    });
  }, [opened, outsideActivityAt, runId]);
}

/** Test seam: forget which marks were sent. */
export function resetOutsideActivityAcknowledgementsForTests(): void {
  sent.clear();
}
