import type { ProxyOptions } from "vite";

import { phoneLinkProxy } from "./vite.phoneFiles";

// Studio dev proxy table (:5174).
// /graphql forwards same-origin to the Rust browser-development adapter.
// /runtime-configuration exposes the adapter's compiled edition and chat host.
// /agent-chat-dev exposes the T3 chat endpoint's public view (no secrets).
// /run-item runs Run item through the adapter while it has a chat host.
// /phone-link reaches a Mac's phone link, for the phone app in a browser, and
// /phone-files its documents, for frames that cannot sign in.
//
// GraphQL subscriptions use an SSE-over-fetch POST. There is
// no WebSocket entry on that route. Terminal bytes attach through the
// adapter's /ws/terminal socket, forwarded with WebSocket upgrades enabled.
export function developmentProxy(
  graphQlOrigin = process.env.MUXED_VITE_GRAPHQL_ORIGIN ?? "http://127.0.0.1:8790",
  phoneLinkOrigin = process.env.TICKETRY_PHONE_LINK_ORIGIN ?? "http://127.0.0.1:45210",
): Record<string, ProxyOptions> {
  return {
    "/graphql/subscribe": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    "/graphql": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    "/documents": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    "/runtime-configuration": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    "/agent-chat-dev": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    "/run-item": {
      target: graphQlOrigin,
      changeOrigin: false,
    },
    ...phoneLinkProxy(phoneLinkOrigin),
    "/ws/terminal": {
      target: graphQlOrigin,
      changeOrigin: false,
      ws: true,
    },
  };
}

export const devProxy = developmentProxy();
