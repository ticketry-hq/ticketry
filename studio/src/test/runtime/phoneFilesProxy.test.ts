import { EventEmitter } from "node:events";
import { describe, expect, it } from "vitest";
import type { ProxyOptions } from "vite";

import { phoneLinkProxy } from "../../../vite.phoneFiles";

const KEY = "x-ticketry-phone-file-key";
const signedIn = { authorization: "Bearer t0ken", "x-ticketry-phone-protocol": "3", [KEY]: "page-1" };

/** The proxy as Vite drives it: one request out, one answer back. */
function server() {
  const rules = phoneLinkProxy("http://127.0.0.1:43999");
  const sides = Object.fromEntries(Object.entries(rules).map(([path, rule]) => {
    const proxy = new EventEmitter();
    rule.configure!(proxy as unknown as Parameters<NonNullable<ProxyOptions["configure"]>>[0], rule);
    return [path, proxy];
  }));
  return {
    rewrite: rules["/phone-files"]!.rewrite!,
    pass(path: "/phone-link" | "/phone-files", url: string, headers: Record<string, string>, statusCode = 200) {
      const sent = new Map(Object.entries(headers));
      const request = { url, headers };
      sides[path]!.emit("proxyReq", {
        setHeader: (name: string, value: string) => sent.set(name, value),
        removeHeader: (name: string) => sent.delete(name),
      }, request);
      const answer = { statusCode, headers: {} as Record<string, string> };
      sides[path]!.emit("proxyRes", answer, request);
      return { sent: Object.fromEntries(sent), answer: answer.headers };
    },
  };
}

describe("the phone page's documents in browser development", () => {
  it("signs a frame's read with the sign-in the page's own call was accepted with", () => {
    const { pass } = server();
    expect(pass("/phone-files", "/phone-files/page-1/doc/a.html", {}).sent).toEqual({});

    const { sent } = pass("/phone-link", "/phone-link/graphql", signedIn);
    expect(sent).toEqual({ authorization: "Bearer t0ken", "x-ticketry-phone-protocol": "3" });

    const file = pass("/phone-files", "/phone-files/page-1/doc/a.html", {});
    expect(file.sent).toEqual({ authorization: "Bearer t0ken", "x-ticketry-phone-protocol": "3" });
    expect(file.answer).toEqual({ "access-control-allow-origin": "*" });
    expect(pass("/phone-files", "/phone-files/another/doc/a.html", {}).sent).toEqual({});
  });

  it("never trusts a sign-in the Mac refused, and drops one it no longer accepts", () => {
    const { pass } = server();
    const read = () => pass("/phone-files", "/phone-files/page-1/doc/a.html", {}).sent;
    pass("/phone-link", "/phone-link/graphql", signedIn, 401);
    expect(read()).toEqual({});
    pass("/phone-link", "/phone-link/graphql", signedIn);
    expect(read()).toHaveProperty("authorization");
    pass("/phone-link", "/phone-link/graphql", signedIn, 401);
    expect(read()).toEqual({});
  });

  it("reaches only documents and attachments", () => {
    const { rewrite } = server();
    expect(rewrite("/phone-files/page-1/doc%201/notes/dot.svg")).toBe("/phone-link/documents/doc%201/notes/dot.svg");
    expect(rewrite("/phone-files/page-1/attachments/42")).toBe("/phone-link/attachments/42");
    expect(rewrite("/phone-files/page-1/../../graphql")).toBe("/phone-link/documents/../../graphql");
  });
});
