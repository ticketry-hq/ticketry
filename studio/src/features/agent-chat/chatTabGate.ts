/**
 * The chat tab is a development feature. It opens only when the build allows
 * it (any non-production build, or one made with TICKETRY_AGENT_CHAT=1) and
 * the page URL asks for it with `?agent-chat=1`, following the
 * conversation-design prototype's gate.
 */
export interface ChatTabGateInputs {
  readonly production: boolean;
  readonly buildFlag: string | undefined;
  readonly search: string;
}

export function chatTabGateOpen({
  production,
  buildFlag,
  search,
}: ChatTabGateInputs): boolean {
  if (production && buildFlag !== "1") return false;
  return new URLSearchParams(search).get("agent-chat") === "1";
}

export function isChatTabGateOpen(): boolean {
  return chatTabGateOpen({
    production: import.meta.env.PROD,
    buildFlag: import.meta.env.VITE_TICKETRY_AGENT_CHAT,
    search: typeof window === "undefined" ? "" : window.location.search,
  });
}
