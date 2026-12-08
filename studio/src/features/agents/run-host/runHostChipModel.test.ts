import { describe, expect, it } from "vitest";
import { installStatus } from "../../../test/chatHostInstallFixture";
import { runHostChipFor, type RunHostChipSources } from "./runHostChipModel";

const desktop: RunHostChipSources = {
  browser: false,
  browserChatHost: null,
  chatBuild: true,
  hostState: "ready",
  defaultHost: "terminal",
  loading: false,
  failed: false,
  installRuntime: true,
  install: installStatus("installed"),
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

  // D-46: a plain Run with nothing installed goes to the terminal (D-9), so
  // the chip must not say Chat; the host status alone reads unknown there.
  it.each(["notInstalled", "unsupported", "damaged", "checking", "failed"] as const)(
    "is hidden while the install is %s, even with a Chat default",
    (state) => {
      expect(runHostChipFor({ ...desktop, hostState: "unknown", defaultHost: "t3_thread", install: installStatus(state) }))
        .toEqual({ kind: "hidden" });
    },
  );

  it("is hidden before the install status is read on desktop, and shown for an external host", () => {
    expect(runHostChipFor({ ...desktop, hostState: "unknown", defaultHost: "t3_thread", install: null }))
      .toEqual({ kind: "hidden" });
    expect(runHostChipFor({ ...desktop, defaultHost: "t3_thread", install: installStatus("external") }))
      .toEqual({ kind: "host", label: "Chat" });
    // The browser branch never reads the install status.
    expect(runHostChipFor({ ...desktop, browser: true, browserChatHost: true, defaultHost: "t3_thread", install: null }))
      .toEqual({ kind: "host", label: "Chat" });
  });
});
