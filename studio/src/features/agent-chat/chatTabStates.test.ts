import { describe, expect, it } from "vitest";
import type { ChatHostStatus } from "../../runtime";
import {
  CHAT_TAB_STATES,
  chatTabStateView,
  effectiveChatTabState,
  hostedChatTabState,
} from "./chatTabStates";

const ERROR_STATES = ["host-unreachable", "sign-in-failed", "select-failed"] as const;

describe("chat tab states", () => {
  it("covers every row of the state table", () => {
    expect([...CHAT_TAB_STATES].sort()).toEqual([
      "browser-development",
      "browser-hosted",
      "covered",
      "host-checking",
      "host-failed",
      "host-off",
      "host-starting",
      "host-unknown",
      "host-unreachable",
      "live",
      "loading",
      "returning",
      "select-failed",
      "sign-in-failed",
      "signing-in",
      "thread-archived",
      "thread-missing",
      "version-mismatch",
      "wandered",
    ]);
  });

  it("gives every non-live state text a screen reader can read", () => {
    for (const state of CHAT_TAB_STATES) {
      if (state === "live" || state === "covered") continue;
      const view = chatTabStateView(state, "boom");
      expect(view.message ?? view.announcement, state).toBeTruthy();
    }
  });

  it("draws nothing over a live chat", () => {
    expect(chatTabStateView("live")).toMatchObject({
      skeleton: false, message: null, icon: null, action: null,
    });
  });

  it("gives every error an icon and a next step, never colour alone", () => {
    for (const state of ERROR_STATES) {
      const view = chatTabStateView(state, "refused");
      expect(view.icon, state).toBe("error");
      expect(view.action, state).toEqual({ kind: "retry", label: "Retry" });
      expect(view.message, state).toBeTruthy();
    }
    expect(chatTabStateView("select-failed", "no thread").message).toBe(
      "Could not open this chat: no thread",
    );
  });

  it("uses the exact Phase 1 copy", () => {
    expect(chatTabStateView("host-unreachable").message).toBe(
      "Chat host is not responding. The agent may still be running.",
    );
    expect(chatTabStateView("sign-in-failed").message).toBe("Could not sign in to the chat host.");
    expect(chatTabStateView("thread-archived").message).toBe("This chat was archived on the chat host.");
    expect(chatTabStateView("thread-missing").message).toBe("This chat no longer exists on the chat host.");
    expect(chatTabStateView("wandered")).toMatchObject({
      skeleton: true,
      message: "This chat left its thread.",
      action: { kind: "back-to-chat", label: "Back to this chat" },
    });
    expect(chatTabStateView("signing-in").delayed).toEqual({
      afterMs: 1000,
      text: "Signing in to the chat host…",
    });
    expect(chatTabStateView("browser-development").message).toBe("Chat opens in the browser");
  });

  it("keeps the skeleton for loading, returning and covered, never the page", () => {
    for (const state of ["loading", "signing-in", "returning", "covered", "wandered"] as const) {
      expect(chatTabStateView(state).skeleton, state).toBe(true);
    }
  });

  it("derives covered only for a chat that would be on screen", () => {
    expect(effectiveChatTabState("live", true)).toBe("covered");
    expect(effectiveChatTabState("live", false)).toBe("live");
    expect(effectiveChatTabState("host-unreachable", true)).toBe("host-unreachable");
  });
});

describe("hosted chat states", () => {
  const host = (state: ChatHostStatus["state"], extra: Partial<ChatHostStatus> = {}): ChatHostStatus => ({
    state, reason: null, found: null, expected: null, ...extra,
  });

  it("puts the host's state ahead of the view's, in order", () => {
    expect(hostedChatTabState(
      host("versionMismatch", { found: "0.0.21", expected: "0.0.22" }), "live",
    )).toEqual({ state: "version-mismatch", reason: "found 0.0.21, expected 0.0.22" });
    expect(hostedChatTabState(host("failed", { reason: "spawnFailed" }), "live"))
      .toEqual({ state: "host-failed", reason: "spawnFailed" });
    expect(hostedChatTabState(host("off"), "live").state).toBe("host-off");
    expect(hostedChatTabState(host("unreachable"), "live").state).toBe("host-unreachable");
    expect(hostedChatTabState(host("starting"), "live").state).toBe("host-starting");
    expect(hostedChatTabState(host("unknown"), "live").state).toBe("host-checking");
    expect(hostedChatTabState(host("unknown"), "live", { checkTimedOut: true }).state)
      .toBe("host-unknown");
    expect(hostedChatTabState(host("off"), "live", { checkTimedOut: true }).state).toBe("host-off");
    expect(hostedChatTabState(host("ready"), "thread-missing").state).toBe("thread-missing");
  });

  it("names what to set when the host is off, with no Retry", () => {
    const view = chatTabStateView("host-off");
    expect(view.message).toContain("TICKETRY_T3_EXECUTABLE");
    expect(view.action).toBeNull();
  });

  it("offers Retry for a stopped host, never for a version mismatch", () => {
    expect(chatTabStateView("host-failed", "gaveUp")).toMatchObject({
      icon: "error",
      action: { kind: "retry-host" },
    });
    expect(chatTabStateView("version-mismatch", "found 1, expected 2")).toMatchObject({
      icon: "error",
      action: null,
    });
    expect(chatTabStateView("version-mismatch", "found 1, expected 2").message)
      .toContain("found 1, expected 2");
  });

  it("says what failed, why and what to do next in words, never the reason code", () => {
    const reasons = ["homeInUse", "managedPolicy", "signInRefused", "spawnFailed", "gaveUp", "settingsRefused"];
    for (const reason of reasons) {
      const message = chatTabStateView("host-failed", reason).message ?? "";
      expect(message, reason).not.toContain(reason);
      expect(message, reason).toMatch(/Retry|restart Ticketry/);
    }
    expect(chatTabStateView("host-failed", "homeInUse").message).toBe(
      "Chat host could not start: another T3 Code server is using this profile's chat home. Quit that server, then Retry.",
    );
    expect(chatTabStateView("host-failed", "spawnFailed").message).toMatch(/^Chat host could not start:/);
    expect(chatTabStateView("host-failed", "gaveUp").message).toMatch(/^Chat host stopped: it failed to start five times/);
    expect(chatTabStateView("host-failed", "somethingNew").message).toMatch(/^Chat host stopped \(somethingNew\)\. Retry/);
  });

  it("offers no Retry for a managed-policy block, which Retry cannot lift", () => {
    expect(chatTabStateView("host-failed", "managedPolicy")).toMatchObject({
      icon: "error",
      action: null,
    });
    expect(chatTabStateView("host-failed", "managedPolicy").message).toContain("restart Ticketry");
  });

  it("never offers a host restart while the status is unknown", () => {
    expect(chatTabStateView("host-checking").action).toBeNull();
    const unknown = chatTabStateView("host-unknown");
    expect(unknown.action).toEqual({ kind: "check-host", label: "Check again" });
    expect(unknown.message).toContain("Chat host status unknown");
    expect(unknown.message).toContain("TICKETRY_T3_EXECUTABLE");
  });

  it("tells a browser that hosted chats need the desktop app", () => {
    expect(chatTabStateView("browser-hosted").message).toBe("Hosted chats open in the desktop app.");
  });
});
