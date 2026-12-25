import { beforeEach, describe, expect, it } from "vitest";

import {
  createUnsentText, EMPTY_CONVERSATION, forgetUnsentText, type ConversationDraft, type OutgoingReply,
} from "./unsentText";

const reply: OutgoingReply = {
  requestId: "r1", runId: "run", text: "Go on", status: "sending", problem: null, after: null,
};

const talk: ConversationDraft = {
  text: "Why?", moduleId: "re", agent: "codex", request: { id: "r2", asks: "that" },
};

beforeEach(() => localStorage.clear());

describe("text the Mac has not taken yet", () => {
  it("survives a reload: replies being written, what is new, and a reply on its way", () => {
    createUnsentText().update(() => ({
      replies: { t1: "half a thought" },
      idea: { name: "New", description: "Details", moduleId: "re" },
      conversation: talk,
      outgoing: [reply],
    }));
    const after = createUnsentText().read();
    expect(after.replies).toEqual({ t1: "half a thought" });
    expect(after.idea).toEqual({ name: "New", description: "Details", moduleId: "re" });
    expect(after.conversation).toEqual(talk);
    // Nobody knows whether it arrived, so it waits for Retry under the same id.
    expect(after.outgoing).toEqual([
      expect.objectContaining({ requestId: "r1", text: "Go on", status: "failed" }),
    ]);
    expect(after.outgoing[0].problem).toMatch(/Retry cannot send it twice/);
  });

  it("does not bring back what was sent", () => {
    createUnsentText().update(() => ({ outgoing: [{ ...reply, status: "sent" }] }));
    expect(createUnsentText().read().outgoing).toEqual([]);
  });

  it("starts empty when storage holds something else", () => {
    for (const broken of [
      "not json", "[]", '{"outgoing":7,"replies":null,"idea":"x","conversation":{"agent":"x","request":3}}',
    ]) {
      localStorage.setItem("ticketry-phone.unsent:v1", broken);
      expect(createUnsentText().read()).toEqual({
        replies: {}, outgoing: [], idea: { name: "", description: "", moduleId: null },
        conversation: EMPTY_CONVERSATION, edits: {},
      });
    }
  });

  it("keeps an edited text with what it started from, and drops a broken one", () => {
    const draft = { text: "mine", startedFrom: "before", version: "v1" };
    createUnsentText().update(() => ({ edits: { a: draft, b: { text: 7 } as never } }));
    expect(createUnsentText().read().edits).toEqual({ a: draft });
  });

  it("leaves nothing behind when the phone leaves its Mac", () => {
    createUnsentText().update(() => ({ replies: { t1: "text" } }));
    forgetUnsentText();
    expect(createUnsentText().read().replies).toEqual({});
  });
});
