import type { AgentChatRuntime } from "./contract";
import { parseAgentChatEndpoint } from "./agentChatEndpoint";

const AGENT_CHAT_DEV_PATH = "/agent-chat-dev";

/**
 * Browser development reads the chat endpoint's public view from the Rust
 * development adapter beside GraphQL. It has no second web view, so it offers
 * no `views`: the chat tab shows a link to the thread instead.
 */
export function browserAgentChat(graphQlApi: string): AgentChatRuntime {
  const url = `${graphQlApi.replace(/\/graphql\/?$/, "")}${AGENT_CHAT_DEV_PATH}`;
  return Object.freeze({
    endpoint: async () => {
      const response = await fetch(url, { cache: "no-store" });
      if (response.status === 404) return null;
      if (!response.ok) {
        throw new Error(`Agent chat endpoint returned ${response.status}`);
      }
      return parseAgentChatEndpoint(await response.json());
    },
  });
}
