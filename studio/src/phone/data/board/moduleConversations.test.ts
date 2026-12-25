import { describe, expect, it } from "vitest";

import type { RunHoldingPayload } from "../../../features/agents/status/types";
import type { PhoneModule } from "../phoneData";
import { ATTIC, sampleId } from "../testing/sampleProject";
import {
  heldRuns, onAnotherMac, sampleConversationRow as row, sampleConversationRun as run, sampleRun,
} from "../testing/sampleRun";
import { conversationRuns, moduleConversations, sameConversationRuns } from "./moduleConversations";

const modules = new Map([1, ATTIC].map((number): [string, PhoneModule] => {
  const id = sampleId("module", number);
  return [id, { id, name: `Module ${number}`, folderLinked: true }];
}));

const listed = (rows: ReturnType<typeof row>[], ...runs: RunHoldingPayload[]) =>
  moduleConversations(rows, conversationRuns(heldRuns(...runs)), modules);
const ids = (...args: Parameters<typeof listed>) => listed(...args).map(({ id }) => id);

const ended = (at: string, end_kind = "exited") => ({ ended_at: at, end_kind });

describe("which runs are conversations", () => {
  it("are chats in a module without a ticket, never a terminal, a shell or a planning run", () => {
    expect(ids(
      [row("terminal", { host: "terminal" }), row("old-terminal", {
        host: "terminal", ...ended("2026-08-22T09:00:00Z"),
      })],
      run("chat"),
      run("terminal", { host: "terminal" }),
      run("shell", { scope: "shell", agent: null, host: "terminal" }),
      run("plan", { scope: "plan" }),
      sampleRun("ticket", 1),
    )).toEqual(["chat"]);
  });

  it("include one that lives on another Mac, by that Mac's name, while it is live", () => {
    const away = { scope: "task", board_location: onAnotherMac("Old Mac") };
    const all = listed([], run("away", away), run("away-over", { ...away, state: "lost" }));
    expect(all.map(({ run: { id, otherMac } }) => [id, otherMac])).toEqual([["away", "Old Mac"]]);
  });

  it("leave out a module Ticketry no longer has, and keep a hidden one", () => {
    expect(ids(
      [], run("hidden", { module_id: sampleId("module", ATTIC) }), run("gone", { module_id: sampleId("module", 7) }),
    )).toEqual(["hidden"]);
  });
});

describe("a conversation", () => {
  it("takes its status from the stream and its name from the list", () => {
    expect(listed([row("chat")], run("chat", { state: "needs_input", agent: "codex" }))[0]).toMatchObject({
      title: "Title of chat", ended: null, moduleId: sampleId("module", 1),
      run: { id: "chat", ticketId: null, agent: "codex", label: "question", since: "2026-08-22T10:05:00Z" },
    });
  });

  it("has a readable name before the list has it, and when nobody named it", () => {
    expect(listed([], run("new"))[0]?.title).toBe("Untitled conversation");
    expect(listed([row("chat", { title: "Untitled instant chat" })], run("chat"))[0]?.title)
      .toBe("Untitled conversation");
  });

  it.each([
    ["exited", "ended"], ["terminated", "ended"], ["lost", "lost"], ["failed", "failed"],
  ])("that the Mac calls %s reads %s", (end_kind, word) => {
    const [one] = listed([row("over", ended("2026-08-22T11:00:00Z", end_kind))]);
    expect([one?.ended, one?.run.since]).toEqual([word, "2026-08-22T11:00:00Z"]);
  });

  it("is over as soon as the stream or the list says so", () => {
    expect(listed([row("chat")], run("chat", { state: "exited" }))[0]?.ended).toBe("ended");
    expect(listed([row("chat", ended("2026-08-22T11:00:00Z", "failed"))], run("chat", { state: "error" }))[0])
      .toMatchObject({ ended: "failed", run: { since: "2026-08-22T11:00:00Z" } });
  });

  it("that failed a step is still live", () => {
    expect(listed([row("chat")], run("chat", { state: "error" }))[0])
      .toMatchObject({ ended: null, run: { label: "failed" } });
  });

  it("is not listed once closed, until something happens in it outside Ticketry", () => {
    const closed_at = "2026-08-22T11:00:00Z";
    expect(ids([row("a", { closed_at, ...ended(closed_at) }), row("b")], run("b", { closed_at }))).toEqual([]);
    const [again] = listed(
      [row("a", { closed_at, ...ended(closed_at) })],
      run("a", { state: "exited", closed_at: null, outside_activity_at: closed_at }),
    );
    expect(again).toMatchObject({ id: "a", outsideActivity: true });
  });
});

it("lists live ones first, and the newest first in each half", () => {
  expect(ids(
    [
      row("first-over", ended("2026-08-22T08:00:00Z")),
      row("last-over", { started_at: "2026-08-22T06:00:00Z", ...ended("2026-08-22T09:00:00Z") }),
    ],
    run("older", { started_at: "2026-08-22T09:00:00Z" }),
    run("newer", { started_at: "2026-08-22T10:30:00Z" }),
  )).toEqual(["newer", "older", "last-over", "first-over"]);
});

it("calls a run's output no news", () => {
  const held = (change: object) => conversationRuns(heldRuns(run("chat", change)));
  expect(sameConversationRuns(held({}), held({ output_sequence: 9 }))).toBe(true);
  expect(sameConversationRuns(held({}), held({ state: "needs_input" }))).toBe(false);
});
