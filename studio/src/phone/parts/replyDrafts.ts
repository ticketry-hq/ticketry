import type { PhoneBoard, PhoneRun, PhoneTicket } from "../data/phoneData";
import type { OutgoingReply, UnsentText } from "./unsentText";

type Replies = Readonly<Record<string, string>>;

/**
 * What a reply being written is kept under: always its own run, so no other
 * agent can ever be sent it. The ticket is named too, for {@link handOver}.
 */
export const replyKey = (run: Pick<PhoneRun, "id" | "ticketId">) =>
  run.ticketId ? `${run.ticketId}:${run.id}` : run.id;

/** Moves one run's words to another, in front of what is there. */
export function moveReply(replies: Replies, from: string, to: string): Replies {
  const { [from]: moved, ...others } = replies;
  if (!moved || from === to) return replies;
  return { ...others, [to]: [moved, others[to]].filter(Boolean).join("\n") };
}

/**
 * Which run a new start on this ticket goes on from, or null. Words written to
 * an agent that is over, or that makes way, are for the next one. Words to one
 * that keeps working beside it stay with that one.
 */
export function goesOnFrom(
  board: PhoneBoard,
  ticket: PhoneTicket,
  replies: Replies,
  makesWay: boolean,
): string | null {
  const shown = board.runByTicket.get(ticket.id);
  if (shown && shown.label !== "failed") {
    // Only the run that is known to be the one the move acts on.
    return makesWay && shown.workflowRun?.id === shown.id ? replyKey(shown) : null;
  }
  const over = Object.keys(replies).filter((key) => key.startsWith(`${ticket.id}:`));
  // With several, nobody can tell whose words these are meant to go on with.
  return over.length === 1 ? over[0]! : null;
}

/** Makes a reply that was not sent its run's draft again, in front of anything typed since. */
export const backToDraft = ({ requestId, text }: OutgoingReply, key: string) =>
  ({ outgoing, replies }: UnsentText) => ({
    outgoing: outgoing.filter((other) => other.requestId !== requestId),
    replies: { ...replies, [key]: [text, replies[key]].filter(Boolean).join("\n") },
  });

/**
 * Adds words to the new conversation being written, after what it says already.
 * With other words it is another request, whatever became of the last one.
 */
export const forNewConversation = (words: string, moduleId: string) =>
  ({ conversation }: UnsentText): Pick<UnsentText, "conversation"> => ({
    conversation: {
      ...conversation,
      text: conversation.text.trim() ? `${conversation.text}\n${words}` : words,
      moduleId,
      request: null,
    },
  });

/** The runs of a ticket, by id, that left words which no agent got. */
export function runsWithWords(ticketId: string, { outgoing, replies }: UnsentText): readonly string[] {
  const start = `${ticketId}:`;
  return [...new Set([
    ...outgoing.filter((reply) => reply.ticketId === ticketId && reply.status === "failed")
      .map(({ runId }) => runId),
    ...Object.keys(replies).filter((key) => key.startsWith(start)).map((key) => key.slice(start.length)),
  ])];
}
