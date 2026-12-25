import { describe, expect, it } from "vitest";

import { onlyRun, type PhoneBoard, type PhoneRun, type PhoneTicket } from "../data/phoneData";
import { goesOnFrom, moveReply, replyKey } from "./replyDrafts";

const ticket = { id: "t1" } as PhoneTicket;
const run = (over: Partial<PhoneRun> = {}): PhoneRun => ({
  ...onlyRun({
    id: "claude", ticketId: "t1", agent: "claude", label: "working", since: "", otherMac: null, chat: true,
  }),
  ...over,
});
const board = (shown?: PhoneRun) =>
  ({ runByTicket: new Map(shown ? [["t1", shown]] : []) }) as unknown as PhoneBoard;

describe("which words a new start goes on from", () => {
  const words = { "t1:claude": "Go on", "t2:claude": "Other ticket", chat: "A conversation" };

  it("are those of the ticket's one ended run", () => {
    expect(goesOnFrom(board(), ticket, words, false)).toBe("t1:claude");
    expect(goesOnFrom(board(run({ label: "failed" })), ticket, words, false)).toBe("t1:claude");
    expect(goesOnFrom(board(), { ...ticket, id: "t3" }, words, false)).toBeNull();
  });

  it("are none when two ended runs have some: whose is meant cannot be told", () => {
    expect(goesOnFrom(board(), ticket, { ...words, "t1:codex": "Mine" }, false)).toBeNull();
  });

  it("are none while the other one works on, unless a move makes it make way", () => {
    expect(goesOnFrom(board(run()), ticket, words, false)).toBeNull();
    expect(goesOnFrom(board(run()), ticket, words, true)).toBe("t1:claude");
    // The move acts on another run than the one the ticket shows.
    const beside = run({ workflowRun: { id: "codex", agent: "codex", label: "working", otherMac: null } });
    expect(goesOnFrom(board(beside), ticket, words, true)).toBeNull();
    expect(goesOnFrom(board(run({ workflowRun: null })), ticket, words, true)).toBeNull();
  });
});

it("moves words in front of what is there, and only when there are any", () => {
  expect(moveReply({ a: "one", b: "two" }, "a", "b")).toEqual({ b: "one\ntwo" });
  const same = { b: "two" };
  expect(moveReply(same, "a", "b")).toBe(same);
  expect(replyKey({ id: "chat", ticketId: null })).toBe("chat");
});
