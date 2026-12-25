import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";

import { usePhoneData } from "../../data/phoneData";
import type { RunConversation } from "../../link/runConversation";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { OutgoingReply } from "../../parts/unsentText";

const words = (text: string) => text.trim().replace(/\s+/g, " ");

/** The chat itself now shows this reply, so the phone's own copy can go. */
export function hasArrived(reply: OutgoingReply, conversation: RunConversation | null): boolean {
  if (!conversation) return false;
  const { entries } = conversation;
  const sentAfter = entries.findIndex((entry) => entry.id === reply.after);
  return entries
    .slice(sentAfter + 1)
    .some((entry) => entry.kind === "person" && words(entry.text) === words(reply.text));
}

/** Replies to one run: shown at once, then confirmed, or kept for another try. */
export function useReplies(
  runId: string,
  draftKey: string,
  conversation: RunConversation | null,
  onSent: () => void,
) {
  const { actions } = usePhoneData();
  const { unsent } = usePhoneShell();
  const all = useSyncExternalStore(unsent.subscribe, () => unsent.read().outgoing);
  const outgoing = useMemo(
    () => all.filter((reply) => reply.runId === runId && !hasArrived(reply, conversation)),
    [all, runId, conversation],
  );

  useEffect(() => {
    if (!all.some((reply) => reply.runId === runId && hasArrived(reply, conversation))) return;
    unsent.update((current) => ({
      outgoing: current.outgoing.filter(
        (reply) => reply.runId !== runId || !hasArrived(reply, conversation),
      ),
    }));
  }, [all, runId, conversation, unsent]);

  const change = useCallback(
    (requestId: string, next: Partial<OutgoingReply>) =>
      unsent.update(({ outgoing: replies }) => ({
        outgoing: replies.map((reply) =>
          reply.requestId === requestId ? { ...reply, ...next } : reply,
        ),
      })),
    [unsent],
  );

  const post = useCallback(
    async ({ requestId, text }: OutgoingReply) => {
      const result = await actions.reply({ requestId, runId, text });
      if (result.ok) {
        change(requestId, { status: "sent", problem: null });
        onSent();
      } else {
        change(requestId, {
          status: "failed",
          problem: result.message,
          ...(result.spent && { requestId: crypto.randomUUID() }),
        });
      }
    },
    [actions, runId, change, onSent],
  );

  const send = useCallback(
    (text: string) => {
      const reply: OutgoingReply = {
        requestId: crypto.randomUUID(),
        runId,
        text,
        status: "sending",
        problem: null,
        after: conversation?.entries.at(-1)?.id ?? null,
      };
      unsent.update((current) => ({ outgoing: [...current.outgoing, reply] }));
      void post(reply);
    },
    [runId, conversation, unsent, post],
  );

  const retry = useCallback(
    (reply: OutgoingReply) => {
      change(reply.requestId, { status: "sending", problem: null });
      void post(reply);
    },
    [change, post],
  );

  /** Puts a failed reply back in the box, in front of anything typed since. */
  const edit = useCallback(
    (reply: OutgoingReply) =>
      unsent.update((current) => ({
        outgoing: current.outgoing.filter((other) => other.requestId !== reply.requestId),
        replies: {
          ...current.replies,
          [draftKey]: [reply.text, current.replies[draftKey]].filter(Boolean).join("\n"),
        },
      })),
    [unsent, draftKey],
  );

  return { outgoing, send, retry, edit };
}
