import type { ConversationEntry, RunConversation } from "../../link/runConversation";
import type { OutgoingReply } from "../../parts/unsentText";

/** The two devices' clocks may be this far apart. */
const CLOCKS_DIFFER_MS = 60_000;

const words = (text: string) => text.trim().replace(/\s+/g, " ");

/** What can be a reply that says this: neither an answer to a question nor what started the agent. */
function messagesSaying(text: string, { entries, truncated }: RunConversation) {
  const start = truncated ? undefined : entries.find((entry) => entry.kind === "person");
  return entries.filter((entry) => entry.kind === "person" && entry !== start && !entry.detail
    && words(entry.text) === words(text));
}

/** What tells a reply sent now from what the chat says already. */
export function sentInto(
  conversation: RunConversation | null,
  text: string,
): Pick<OutgoingReply, "after" | "known" | "sentAt" | "turnedDown"> {
  return {
    after: conversation?.entries.at(-1)?.id ?? null,
    known: conversation ? messagesSaying(text, conversation).map(({ id }) => id) : undefined,
    sentAt: new Date().toISOString(),
    turnedDown: undefined,
  };
}

/** Those that are new since the reply was sent, so far as this phone can tell. */
function newSince(reply: OutgoingReply, said: readonly ConversationEntry[], { entries }: RunConversation) {
  const at = entries.findIndex((entry) => entry.id === reply.after);
  if (at < 0 && !reply.known) return [];
  const after = new Set(entries.slice(at + 1));
  const earliest = Date.parse(reply.sentAt ?? "") - CLOCKS_DIFFER_MS;
  return said.filter((entry) => after.has(entry) && !reply.known?.includes(entry.id)
    // The chat on screen may have been read long before the reply was sent.
    && !(Date.parse(entry.at ?? "") < earliest));
}

/** The chat's own copy of each of these replies, which all say the same. */
function copiesOf(replies: readonly OutgoingReply[], conversation: RunConversation) {
  const said = messagesSaying(replies[0]!.text, conversation);
  const copies = new Map<OutgoingReply, string>();
  const free = (reply: OutgoingReply, among: readonly ConversationEntry[]) =>
    among.filter(({ id }) => !reply.taken?.includes(id) && ![...copies.values()].includes(id));

  // The Mac says these arrived: only which message it is is open, and an old one will do.
  const sent = replies.filter((reply) => reply.status === "sent");
  for (const reply of [...sent.filter(({ known }) => known), ...sent.filter(({ known }) => !known)]) {
    const copy = reply.known
      ? free(reply, said).find(({ id }) => !reply.known!.includes(id))
      : free(reply, said).at(-1);
    if (copy) copies.set(reply, copy.id);
  }

  // With fewer new messages than other replies, nobody here knows which of them arrived.
  // Keeping them all is the safe mistake: Retry asks the Mac, and cannot send one twice.
  const open = replies.filter((reply) => reply.status !== "sent" && !reply.turnedDown);
  const found = new Map<OutgoingReply, string>();
  for (const reply of open) {
    const copy = free(reply, newSince(reply, said, conversation))
      .find(({ id }) => ![...found.values()].includes(id));
    if (copy) found.set(reply, copy.id);
  }
  if (found.size === open.length) found.forEach((id, reply) => copies.set(reply, id));
  return copies;
}

/**
 * Parts one run's replies into those the chat now shows itself, whose copy
 * here can go, and those still waiting. One message is only ever one reply.
 */
export function partArrived(
  replies: readonly OutgoingReply[],
  conversation: RunConversation | null,
): { readonly waiting: readonly OutgoingReply[]; readonly arrived: readonly OutgoingReply[] } {
  if (!conversation) return { waiting: replies, arrived: [] };
  const arrived: OutgoingReply[] = [];
  let waiting = replies;
  for (const text of new Set(replies.map((reply) => words(reply.text)))) {
    const same = replies.filter((reply) => words(reply.text) === text);
    const copies = copiesOf(same, conversation);
    if (!copies.size) continue;
    arrived.push(...copies.keys());
    // One that went by an old message leaves its own still to come, which would pass for another's.
    const guessed = [...copies.keys()].some((reply) => !reply.known);
    waiting = waiting.filter((reply) => !copies.has(reply)).map((reply) => !same.includes(reply) ? reply : {
      ...reply,
      taken: [...reply.taken ?? [], ...copies.values()],
      ...(guessed && { after: null, known: undefined }),
    });
  }
  return { waiting, arrived };
}
