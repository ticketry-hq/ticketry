/**
 * Two gates. Chat itself (hosted chat rows, chat tabs, the chat-host status)
 * is available in any non-production build and in one made with
 * TICKETRY_AGENT_CHAT=1. The Phase 1 development thread map (a chat tab beside
 * a terminal run, read from the endpoint's run-to-thread map) also needs the
 * page URL to ask for it with `?agent-chat=1`.
 */
export interface ChatBuildInputs {
  readonly production: boolean;
  readonly buildFlag: string | undefined;
}

export interface ChatTabGateInputs extends ChatBuildInputs {
  readonly search: string;
}

export function chatAvailableFor({ production, buildFlag }: ChatBuildInputs): boolean {
  return !production || buildFlag === "1";
}

export function chatTabGateOpen(inputs: ChatTabGateInputs): boolean {
  if (!chatAvailableFor(inputs)) return false;
  return new URLSearchParams(inputs.search).get("agent-chat") === "1";
}

function buildInputs(): ChatBuildInputs {
  return {
    production: import.meta.env.PROD,
    buildFlag: import.meta.env.VITE_TICKETRY_AGENT_CHAT,
  };
}

/** Whether this build offers chat at all. */
export function chatAvailable(): boolean {
  return chatAvailableFor(buildInputs());
}

/** Whether the development run-to-thread map adds chat tabs beside terminals. */
export function devThreadsMapEnabled(): boolean {
  return chatTabGateOpen({
    ...buildInputs(),
    search: typeof window === "undefined" ? "" : window.location.search,
  });
}
