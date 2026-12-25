import { describe, expect, it } from "vitest";

import type { RunHoldingPayload } from "../../../features/agents/status/types";
import type { PhoneModule } from "../phoneData";
import { ATTIC, rawId, sampleId } from "../testing/sampleProject";
import {
  heldRuns, onAnotherMac, sampleConversationElsewhere as elsewhere, sampleConversationRow as row,
  sampleConversationRun as run, sampleRun,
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
    const all = listed(
      [],
      elsewhere("away", "Old Mac", { state: "needs_input" }),
      elsewhere("over", "Old Mac", { state: "exited" }),
      elsewhere("lost", "Old Mac", { state: "lost" }),
      elsewhere("terminal", "Old Mac", { host: "terminal" }),
      sampleRun("ticket", 1, { board_location: onAnotherMac("Old Mac") }),
    );
    expect(all).toEqual([{
      id: "board:mac-2:away", title: "Untitled conversation", moduleId: sampleId("module", 1),
      ended: null, outsideActivity: false,
      run: expect.objectContaining({ ticketId: null, label: "question", otherMac: "Old Mac" }),
    }]);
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

  it("keeps a name the person gave, also in the words the Mac has for no name", () => {
    const words = "Untitled instant chat";
    const titles = (user_title: string | null) => [
      listed([row("chat", { title: words, user_title })], run("chat"))[0]?.title,
      listed([row("over", { title: words, user_title, ...ended("2026-08-22T11:00:00Z") })])[0]?.title,
    ];
    expect(titles(words)).toEqual([words, words]);
    expect(titles(null)).toEqual(["Untitled conversation", "Untitled conversation"]);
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

  it("is not listed once the list has it closed, though the run held here has not heard of its end", () => {
    const at = "2026-08-22T11:00:00Z";
    expect(ids([row("a", { closed_at: at, ...ended(at) })], run("a", { state: "starting" }))).toEqual([]);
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

describe("an ended one that the Mac's list does not name", () => {
  const at = (minute: number) => `2026-08-22T11:${String(minute).padStart(2, "0")}:00Z`;
  /** `count` rows that ended in the minutes from 11:10 on. */
  const endedRows = (count: number, change: Parameters<typeof row>[1] = {}) =>
    Array.from({ length: count }, (_, index) => row(`row-${index}`, { ...ended(at(10 + index)), ...change }));
  const over = (id: string, minute: number) => run(id, { state: "exited", updated_at: at(minute) });

  it("shows at once while the list still has room for it, or older ones than it", () => {
    expect(ids(endedRows(19), over("fresh", 5))).toHaveLength(20);
    expect(ids(endedRows(20), over("fresh", 40))[0]).toBe("fresh");
    expect(ids([], over("fresh", 5))).toEqual(["fresh"]);
  });

  it("is off the list once the Mac names twenty that ended later in its module", () => {
    expect(ids(endedRows(20), over("displaced", 9))).not.toContain("displaced");
    // Used again outside Ticketry, it is still not one of the twenty.
    expect(ids(endedRows(20), run("displaced", {
      state: "lost", updated_at: at(9), outside_activity_at: at(50),
    }))).toHaveLength(20);
  });

  it("is not pushed out by closed chats, live ones or another module's", () => {
    const fresh = over("fresh", 5);
    expect(ids([...endedRows(19), row("closed", { ...ended(at(50)), closed_at: at(51) })], fresh)).toContain("fresh");
    expect(ids([...endedRows(19), row("live")], fresh, run("live"))).toContain("fresh");
    expect(ids(endedRows(20, { module_id: rawId("module", ATTIC) }), fresh)).toContain("fresh");
  });

  it("does not come back while one of the twenty is closed and the list is read again", () => {
    const closing = run("row-3", { state: "exited", updated_at: at(13), closed_at: at(50) });
    const shown = ids(endedRows(20), over("displaced", 9), closing);
    expect(shown).toHaveLength(19);
    expect(shown).not.toContain("displaced");
  });

  it("gives way in the Mac's own order when all ended at the same time", () => {
    const together = Array.from({ length: 20 }, (_, index) => row(`m-${index}`, ended(at(10))));
    expect(ids(together, over("a", 10))).not.toContain("a");
    expect(ids(together, over("z", 10))).toContain("z");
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
