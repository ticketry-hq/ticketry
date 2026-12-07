import { describe, expect, it } from "vitest";
import {
  CHAT_TAB_STATES,
  chatTabStateView,
  effectiveChatTabState,
} from "./chatTabStates";

const ERROR_STATES = ["host-unreachable", "sign-in-failed", "select-failed"] as const;

describe("chat tab states", () => {
  it("covers every Phase 1 row of the state table", () => {
    expect([...CHAT_TAB_STATES].sort()).toEqual([
      "browser-development",
      "covered",
      "host-unreachable",
      "live",
      "loading",
      "returning",
      "select-failed",
      "sign-in-failed",
      "signing-in",
      "thread-archived",
      "thread-missing",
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
