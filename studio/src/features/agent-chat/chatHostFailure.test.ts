import { describe, expect, it } from "vitest";
import {
  attachedHostNeedsSettings,
  attachedHostSentence,
  chatHostFailureCopy,
  T3_CODE_NOT_CONNECTED,
  T3_CODE_NOT_RUNNING,
} from "./chatHostFailure";

const SIGN_IN =
  "T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link in Settings > Conversations.";
const SERVER =
  "A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link in Settings > Conversations.";

describe("an attached launch's failure copy (Phase 6 S7)", () => {
  it("names a refused sign-in and a changed server, and retries neither", () => {
    expect(chatHostFailureCopy("signInExpired", { attached: true })).toEqual({ message: SIGN_IN, retry: false });
    expect(chatHostFailureCopy("serverChanged", { attached: true })).toEqual({ message: SERVER, retry: false });
  });

  it("names T3 Code for any other failure, with Check again and never the chat host", () => {
    const copy = chatHostFailureCopy("spawnFailed", { attached: true });
    expect(copy.retry).toBe(true);
    expect(copy.message).toBe("Ticketry could not use T3 Code (spawnFailed). Open T3 Code, then Check again.");
    expect(copy.message).not.toMatch(/chat host|Restart|TICKETRY_T3_EXECUTABLE/i);
  });

  it("leaves the built-in host's copy as it was", () => {
    expect(chatHostFailureCopy("bogus").message).toMatch(/^Chat host stopped \(bogus\)\. Retry to start it again\./);
  });
});

describe("an attached launch's one-line sentence", () => {
  it.each([
    ["off", null, T3_CODE_NOT_CONNECTED, true],
    ["unreachable", null, T3_CODE_NOT_RUNNING, false],
    ["unknown", null, T3_CODE_NOT_RUNNING, false],
    ["failed", "signInExpired", SIGN_IN, true],
    ["failed", "serverChanged", SERVER, true],
    ["failed", "spawnFailed", T3_CODE_NOT_RUNNING, false],
  ] as const)("%s (%s) reads its own sentence and points at Settings only when a link is needed", (state, reason, sentence, settings) => {
    expect(attachedHostSentence({ state, reason })).toBe(sentence);
    expect(attachedHostNeedsSettings({ state, reason })).toBe(settings);
  });
});
