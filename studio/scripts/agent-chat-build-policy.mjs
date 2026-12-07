// T3 chat tabs (Phase 1) are a development and acceptance feature.
// TICKETRY_AGENT_CHAT=1 compiles the desktop host's `agent-chat-dev` Cargo
// feature and tells the page, through Vite, to offer chat tabs. Unset (or any
// other value) changes nothing: no feature, no page flag, no log line.

export const AGENT_CHAT_VARIABLE = "TICKETRY_AGENT_CHAT";
export const AGENT_CHAT_CARGO_FEATURE = "agent-chat-dev";
export const AGENT_CHAT_PAGE_VARIABLE = "VITE_TICKETRY_AGENT_CHAT";

export function agentChatEnabled(environment) {
  return environment[AGENT_CHAT_VARIABLE] === "1";
}

/** Extra Cargo features for a desktop build in this environment. */
export function agentChatFeatureArguments(environment) {
  return agentChatEnabled(environment) ? [AGENT_CHAT_CARGO_FEATURE] : [];
}

/** Variables the page's Vite build reads. */
export function agentChatPageEnvironment(environment) {
  return agentChatEnabled(environment) ? { [AGENT_CHAT_PAGE_VARIABLE]: "1" } : {};
}

/** The one launch log line, or undefined when chat is off. */
export function agentChatDescription(environment) {
  return agentChatEnabled(environment) ? "Agent chat: on" : undefined;
}
