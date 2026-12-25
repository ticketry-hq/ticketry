import { beforeEach, describe, expect, it } from "vitest";

import {
  createUnsentText, EMPTY_CONVERSATION, fileOldUnsentText, forgetUnsentText, type ConversationDraft, type OutgoingReply,
} from "./unsentText";

const reply: OutgoingReply = {
  requestId: "r1", runId: "run", ticketId: "t1", text: "Go on", status: "sending", problem: null, after: null,
};

const talk: ConversationDraft = {
  text: "Why?", moduleId: "re", agent: "codex", request: { id: "r2", asks: "that" },
};

beforeEach(() => localStorage.clear());

describe("text the Mac has not taken yet", () => {
  it("survives a reload: replies being written, what is new, and a reply on its way", () => {
    createUnsentText("mac").update(() => ({
      replies: { t1: "half a thought" },
      idea: { name: "New", description: "Details", moduleId: "re" },
      conversation: talk,
      outgoing: [reply],
    }));
    const after = createUnsentText("mac").read();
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
    createUnsentText("mac").update(() => ({ outgoing: [{ ...reply, status: "sent" }] }));
    expect(createUnsentText("mac").read().outgoing).toEqual([]);
  });

  it("brings back a reply the Mac never confirmed, under the same id", () => {
    const waiting = { ...reply, status: "unconfirmed" } as const;
    createUnsentText("mac").update(() => ({ outgoing: [waiting] }));
    expect(createUnsentText("mac").read().outgoing).toEqual([waiting]);
  });

  it("starts empty when storage holds something else", () => {
    for (const broken of [
      "not json", "[]", '{"outgoing":7,"replies":null,"idea":"x","conversation":{"agent":"x","request":3}}',
    ]) {
      localStorage.setItem("ticketry-phone.unsent:v2:mac", broken);
      expect(createUnsentText("mac").read()).toEqual({
        replies: {}, outgoing: [], idea: { name: "", description: "", moduleId: null },
        conversation: EMPTY_CONVERSATION, edits: {}, requests: {},
      });
    }
  });

  it("keeps an edited text with what it started from, and drops a broken one", () => {
    const draft = { text: "mine", startedFrom: "before", version: "v1" };
    createUnsentText("mac").update(() => ({ edits: { a: draft, b: { text: 7 } as never } }));
    expect(createUnsentText("mac").read().edits).toEqual({ a: draft });
  });

  it("leaves nothing behind when the phone leaves its Mac", () => {
    createUnsentText("mac").update(() => ({ replies: { t1: "text" } }));
    forgetUnsentText("mac");
    expect(createUnsentText("mac").read().replies).toEqual({});
  });

  it("belongs to one Mac, and leaving another one leaves it alone", () => {
    createUnsentText("mac").update(() => ({ conversation: talk, outgoing: [reply] }));
    expect(createUnsentText("other").read()).toMatchObject({ conversation: EMPTY_CONVERSATION, outgoing: [] });
    forgetUnsentText("other");
    expect(createUnsentText("mac").read().conversation).toEqual(talk);
  });

  it("is not kept again by an answer that comes after the phone left", () => {
    const before = createUnsentText("mac");
    before.update(() => ({ outgoing: [reply], replies: { t1: "text" } }));
    forgetUnsentText("mac");
    before.update(() => ({ outgoing: [{ ...reply, status: "failed" }] }));
    expect(createUnsentText("mac").read()).toMatchObject({ outgoing: [], replies: {} });
    // Paired again, it keeps what is written from then on.
    createUnsentText("mac").update(() => ({ replies: { t1: "new" } }));
    before.update(() => ({ outgoing: [] }));
    expect(createUnsentText("mac").read().replies).toEqual({ t1: "new" });
  });

  it("filed before there was a Mac to it goes to the paired one, and never over newer words", () => {
    const old = JSON.stringify({ replies: { t1: "old" } });
    localStorage.setItem("ticketry-phone.unsent:v1", old);
    fileOldUnsentText("mac");
    expect(createUnsentText("mac").read().replies).toEqual({ t1: "old" });
    createUnsentText("mac").update(() => ({ replies: { t1: "new" } }));
    localStorage.setItem("ticketry-phone.unsent:v1", old);
    fileOldUnsentText("mac");
    expect(createUnsentText("mac").read().replies).toEqual({ t1: "new" });
    localStorage.setItem("ticketry-phone.unsent:v1", old);
    fileOldUnsentText(null);
    expect(localStorage).toHaveLength(1);
  });
});
