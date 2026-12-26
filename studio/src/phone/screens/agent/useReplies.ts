import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";

import { usePhoneData, type ActionFailure, type PhoneRun } from "../../data/phoneData";
import type { RunConversation } from "../../link/runConversation";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { backToDraft, replyKey } from "../../parts/replyDrafts";
import type { OutgoingReply } from "../../parts/unsentText";
import { partArrived, sentInto } from "./arrivedReplies";
import { useAskAgain } from "./useAskAgain";

/**
 * Replies to one run: shown at once, then confirmed, or kept for another try.
 * `onSent` is for a reply the agent has, by the Mac's word or in the chat itself.
 */
export function useReplies(
  { id: runId, ticketId }: PhoneRun,
  conversation: RunConversation | null,
  onSent: () => void,
) {
  const { actions } = usePhoneData();
  const { unsent } = usePhoneShell();
  const all = useSyncExternalStore(unsent.subscribe, () => unsent.read().outgoing);
  const outgoing = useMemo(
    () => partArrived(all.filter((reply) => reply.runId === runId), conversation).waiting,
    [all, runId, conversation],
  );

  useEffect(() => {
    const { waiting, arrived } = partArrived(
      unsent.read().outgoing.filter((reply) => reply.runId === runId),
      conversation,
    );
    if (!arrived.length) return;
    unsent.update((current) => ({
      outgoing: current.outgoing.flatMap((reply) => reply.runId !== runId
        ? [reply]
        : waiting.filter(({ requestId }) => requestId === reply.requestId)),
    }));
    if (arrived.some((reply) => reply.status === "unconfirmed")) onSent();
  }, [all, runId, conversation, unsent, onSent]);

  /** Null once the chat showed it. */
  const statusOf = useCallback(
    (requestId: string) =>
      unsent.read().outgoing.find((reply) => reply.requestId === requestId)?.status ?? null,
    [unsent],
  );

  const change = useCallback(
    (requestId: string, next: Partial<OutgoingReply>) =>
      unsent.update(({ outgoing: replies }) => ({
        outgoing: replies.map((reply) =>
          reply.requestId === requestId ? { ...reply, ...next } : reply,
        ),
      })),
    [unsent],
  );

  const fail = useCallback(
    (requestId: string, { message, spent }: ActionFailure) =>
      change(requestId, {
        status: "failed",
        problem: message,
        ...(spent && { requestId: crypto.randomUUID(), turnedDown: true }),
      }),
    [change],
  );

  const post = useCallback(
    async ({ requestId, text }: OutgoingReply) => {
      const result = await actions.reply({ requestId, runId, text });
      if (result.ok) {
        const sent = result.value.confirmed || statusOf(requestId) === null;
        change(requestId, { status: sent ? "sent" : "unconfirmed", problem: null });
        if (sent) onSent();
      } else {
        fail(requestId, result);
      }
    },
    [actions, runId, change, fail, statusOf, onSent],
  );

  const ask = useCallback(
    async (reply: OutgoingReply) => {
      const result = await actions.reply({ requestId: reply.requestId, runId, text: reply.text });
      // The chat may have shown it meanwhile, and a question that failed says nothing about it.
      if (statusOf(reply.requestId) !== "unconfirmed" || (!result.ok && !result.spent)) return;
      if (!result.ok) fail(reply.requestId, result);
      else if (result.value.confirmed) {
        change(reply.requestId, { status: "sent" });
        onSent();
      }
    },
    [actions, runId, change, fail, statusOf, onSent],
  );
  useAskAgain(
    useMemo(() => outgoing.filter((reply) => reply.status === "unconfirmed"), [outgoing]),
    ask,
  );

  const send = useCallback(
    (text: string) => {
      const reply: OutgoingReply = {
        requestId: crypto.randomUUID(),
        runId,
        ticketId,
        text,
        status: "sending",
        problem: null,
        ...sentInto(conversation, text),
      };
      unsent.update((current) => ({ outgoing: [...current.outgoing, reply] }));
      void post(reply);
    },
    [runId, ticketId, conversation, unsent, post],
  );

  const retry = useCallback(
    (reply: OutgoingReply) => {
      change(reply.requestId, {
        status: "sending",
        problem: null,
        // The Mac never gave the agent the last one, so this is a new message.
        ...(reply.turnedDown && sentInto(conversation, reply.text)),
      });
      void post(reply);
    },
    [conversation, change, post],
  );

  /** Puts a failed reply back in the box, to change it. */
  const edit = useCallback(
    (reply: OutgoingReply) => unsent.update(backToDraft(reply, replyKey({ id: runId, ticketId }))),
    [unsent, runId, ticketId],
  );

  return { outgoing, send, retry, edit };
}
