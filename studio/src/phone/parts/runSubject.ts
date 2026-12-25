import type { PhoneBoard, PhoneConversation, PhoneRun, PhoneTicket } from "../data/phoneData";
import type { AgentPlace } from "../navigation/navigationStack";

/** What an agent is there for. Lists, the agent screen and its sheets read this, never which kind it is. */
export type RunSubject =
  | { readonly kind: "ticket"; readonly ticket: PhoneTicket }
  | { readonly kind: "conversation"; readonly conversation: PhoneConversation };

export const ticketSubject = (ticket: PhoneTicket): RunSubject => ({ kind: "ticket", ticket });
export const conversationSubject = (conversation: PhoneConversation): RunSubject => ({
  kind: "conversation",
  conversation,
});

/** Null when the run belongs to nothing on the board. */
export function subjectOf(board: PhoneBoard, run: PhoneRun): RunSubject | null {
  if (run.ticketId) {
    const ticket = board.ticketById.get(run.ticketId);
    return ticket ? ticketSubject(ticket) : null;
  }
  const conversation = board.conversationById.get(run.id);
  return conversation ? conversationSubject(conversation) : null;
}

/**
 * A ticket's agent that failed is over: it is cleared, or started again. A
 * conversation goes on after a failed step, until it has ended.
 */
export const isOverByFailure = (subject: RunSubject, run: PhoneRun | null) =>
  subject.kind === "ticket" && run?.label === "failed";

/** Tells subjects apart in a list. */
export const subjectKey = (subject: RunSubject) =>
  subject.kind === "ticket" ? subject.ticket.id : subject.conversation.id;

export const subjectModuleId = (subject: RunSubject) =>
  subject.kind === "ticket" ? subject.ticket.moduleId : subject.conversation.moduleId;

/** In a button or a message: a ticket's number, a conversation's name. */
export const subjectName = (subject: RunSubject) =>
  subject.kind === "ticket" ? subject.ticket.key : subject.conversation.title;

/** `on TKT-7`, or `in “Weekly report”`. */
export const atSubject = (subject: RunSubject) =>
  subject.kind === "ticket" ? `on ${subject.ticket.key}` : `in “${subject.conversation.title}”`;

export const subjectPlace = (subject: RunSubject): AgentPlace =>
  subject.kind === "ticket"
    ? { screen: "agent", ticketId: subject.ticket.id }
    : { screen: "conversation", runId: subject.conversation.id };
