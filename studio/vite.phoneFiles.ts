import type { IncomingMessage } from "node:http";
import type { ProxyOptions } from "vite";

/** Set by the page on its signed calls: what it will name its frames by. */
const FILE_KEY = "x-ticketry-phone-file-key";
const PROTOCOL = "x-ticketry-phone-protocol";

const addressed = (request: IncomingMessage & { originalUrl?: string }) =>
  request.originalUrl ?? request.url ?? "";

/**
 * Documents for the phone page in a browser, where no Rust can add the
 * sign-in a frame cannot send. The page's own signed calls carry a random key;
 * this process remembers which sign-in came with it, once the Mac has accepted
 * it, and adds that sign-in to `/phone-files/<key>/…`. So an address holds the
 * key and never the sign-in, and a design that reads its own address can read
 * files at most, as in the app.
 */
export function phoneLinkProxy(target: string): Record<string, ProxyOptions> {
  const signIns = new Map<string, { authorization: string; protocol: string }>();
  return {
    "/phone-link": {
      target,
      changeOrigin: false,
      configure(proxy) {
        proxy.on("proxyReq", (outgoing) => outgoing.removeHeader(FILE_KEY));
        proxy.on("proxyRes", ({ statusCode = 500 }, { headers }) => {
          const { authorization, [FILE_KEY]: key, [PROTOCOL]: protocol } = headers;
          if (typeof key !== "string" || !authorization || typeof protocol !== "string") return;
          if (statusCode === 401) signIns.delete(key);
          else if (statusCode < 300) signIns.set(key, { authorization, protocol });
        });
      },
    },
    "/phone-files": {
      target,
      changeOrigin: false,
      rewrite: (path) => path
        .replace(/^\/phone-files\/[^/]+\/attachments\//, "/phone-link/attachments/")
        .replace(/^\/phone-files\/[^/]+\//, "/phone-link/documents/"),
      configure(proxy) {
        proxy.on("proxyReq", (outgoing, request) => {
          const signIn = signIns.get(addressed(request).split("/")[2] ?? "");
          if (!signIn) return;
          outgoing.setHeader("authorization", signIn.authorization);
          outgoing.setHeader(PROTOCOL, signIn.protocol);
        });
        // A design's frame has no origin; the app's scheme answers it the same way.
        proxy.on("proxyRes", (answer) => {
          answer.headers["access-control-allow-origin"] = "*";
        });
      },
    },
  };
}
