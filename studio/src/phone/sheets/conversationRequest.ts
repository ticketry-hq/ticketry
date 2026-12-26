import type { ConversationDraft, ConversationRequest } from "../parts/unsentText";

type Asked = Pick<ConversationDraft, "text" | "moduleId" | "agent">;

const asks = ({ text, moduleId, agent }: Asked) => JSON.stringify([moduleId, agent, text.trim()]);

/** Whether this request is for exactly what the draft says now. */
export const isRequestFor = (request: ConversationRequest | null, draft: Asked) =>
  request?.asks === asks(draft);

/**
 * The request a Start makes. The same module, agent and words are the same
 * request, also in a sheet or an app opened again, so a try whose answer was
 * lost can never start a second agent.
 */
export const requestFor = (draft: ConversationDraft): ConversationRequest =>
  draft.request && isRequestFor(draft.request, draft)
    ? draft.request
    : { id: crypto.randomUUID(), asks: asks(draft) };
