import { describe, expect, it } from "vitest";

import { developmentProxy } from "../../../vite.proxy";

describe("developmentProxy", () => {
  it("routes HTTP traffic to the selected instance backend", () => {
    const proxy = developmentProxy("http://127.0.0.1:43210");

    expect(proxy["/graphql/subscribe"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/graphql"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/documents"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/runtime-configuration"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/agent-chat-dev"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/run-item"].target).toBe("http://127.0.0.1:43210");
    expect(proxy["/graphql"].changeOrigin).toBe(false);
  });

  it("sends the phone app to its Mac's phone link, not to the GraphQL adapter", () => {
    const proxy = developmentProxy("http://127.0.0.1:43210", "http://127.0.0.1:43999");

    expect(proxy["/phone-link"]).toMatchObject({ target: "http://127.0.0.1:43999", changeOrigin: false });
    expect(proxy["/phone-files"]).toMatchObject({ target: "http://127.0.0.1:43999", changeOrigin: false });
  });

  it("keeps streaming subscriptions on HTTP instead of a WebSocket", () => {
    // The subscription route is a streaming HTTP response.
    const proxy = developmentProxy("http://127.0.0.1:43210");

    expect(proxy["/graphql/subscribe"].ws).toBeUndefined();
    expect(proxy["/graphql"].ws).toBeUndefined();
  });

  it("forwards the terminal attach socket with WebSocket upgrades", () => {
    const proxy = developmentProxy("http://127.0.0.1:43210");

    expect(proxy["/ws/terminal"]).toEqual({
      target: "http://127.0.0.1:43210",
      changeOrigin: false,
      ws: true,
    });
    // Only the intended PTY WebSocket route carries the upgrade flag.
    expect(Object.keys(proxy)).toEqual([
      "/graphql/subscribe",
      "/graphql",
      "/documents",
      "/runtime-configuration",
      "/agent-chat-dev",
      "/run-item",
      "/phone-link",
      "/phone-files",
      "/ws/terminal",
    ]);
  });
});
