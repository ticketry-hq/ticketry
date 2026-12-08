// T3 chat tabs ship in release builds; development and acceptance builds
// stay opt-in. TICKETRY_AGENT_CHAT=1 compiles the desktop host's `agent-chat`
// Cargo feature and tells the page, through Vite, to offer chat tabs. In a
// development build unset (or any other value) changes nothing: no feature,
// no page flag, no log line. A release build reads the variable through
// releaseAgentChatEnvironment: unset or 1 is on, 0 is off.

export const AGENT_CHAT_VARIABLE = "TICKETRY_AGENT_CHAT";
export const AGENT_CHAT_CARGO_FEATURE = "agent-chat";
export const AGENT_CHAT_PAGE_VARIABLE = "VITE_TICKETRY_AGENT_CHAT";

export function agentChatEnabled(environment) {
  return environment[AGENT_CHAT_VARIABLE] === "1";
}

/**
 * A release build's environment: unset or "1" gives a copy with
 * TICKETRY_AGENT_CHAT "1", "0" a copy without it; anything else throws.
 */
export function releaseAgentChatEnvironment(environment) {
  const value = environment[AGENT_CHAT_VARIABLE];
  if (value === undefined || value === "1") return { ...environment, [AGENT_CHAT_VARIABLE]: "1" };
  if (value === "0") {
    const { [AGENT_CHAT_VARIABLE]: _off, ...rest } = environment;
    return rest;
  }
  throw new Error(`${AGENT_CHAT_VARIABLE} must be unset, 1 or 0 for a release build; got ${JSON.stringify(value)}`);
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
