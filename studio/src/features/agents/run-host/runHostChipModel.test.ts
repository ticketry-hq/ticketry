import { describe, expect, it } from "vitest";
import { runHostChipFor, type RunHostChipSources } from "./runHostChipModel";

const desktop: RunHostChipSources = {
  browser: false,
  browserChatHost: null,
  chatBuild: true,
  hostState: "ready",
  defaultHost: "terminal",
  loading: false,
  failed: false,
};

describe("Run item host chip", () => {
  it("reports the stored default", () => {
    expect(runHostChipFor(desktop)).toEqual({ kind: "host", label: "Terminal" });
    expect(runHostChipFor({ ...desktop, defaultHost: "t3_thread" }))
      .toEqual({ kind: "host", label: "Chat" });
  });

  it("says it is loading until the default is read, and hides on a failed read", () => {
    expect(runHostChipFor({ ...desktop, defaultHost: undefined, loading: true }))
      .toEqual({ kind: "loading" });
    expect(runHostChipFor({ ...desktop, defaultHost: undefined, failed: true }))
      .toEqual({ kind: "hidden" });
  });

  it("is a plain Run with no chat host, and Terminal in the browser", () => {
    expect(runHostChipFor({ ...desktop, hostState: "off", defaultHost: "t3_thread" }))
      .toEqual({ kind: "hidden" });
    expect(runHostChipFor({ ...desktop, chatBuild: false })).toEqual({ kind: "hidden" });
    expect(runHostChipFor({
      ...desktop,
      browser: true,
      browserChatHost: false,
      defaultHost: "t3_thread",
    })).toEqual({ kind: "host", label: "Terminal" });
  });

  // TICKETRY_ADAPTER_CHAT_HOST=1: Rust sends a plain Run to the stored
  // default, so the chip says where it goes, though the page's chat host
  // status always reads Off in the browser.
  it("in the browser with the adapter's chat host follows the stored default", () => {
    const browser = { ...desktop, browser: true, hostState: "off" as const };
    expect(runHostChipFor({ ...browser, browserChatHost: true, defaultHost: "t3_thread" }))
      .toEqual({ kind: "host", label: "Chat" });
    expect(runHostChipFor({ ...browser, browserChatHost: true }))
      .toEqual({ kind: "host", label: "Terminal" });
    expect(runHostChipFor({ ...browser, browserChatHost: null }))
      .toEqual({ kind: "loading" });
    expect(runHostChipFor({
      ...browser,
      browserChatHost: true,
      defaultHost: undefined,
      failed: true,
    })).toEqual({ kind: "hidden" });
  });
});
