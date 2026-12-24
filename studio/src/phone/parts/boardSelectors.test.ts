import { describe, expect, it } from "vitest";

import { onlyRun, type PhoneRun, type RunLabel } from "../data/phoneData";
import { DEMO_MODULES, demoBoard, demoId, demoTickets } from "../demo/demoTickets";
import { isEarlier, moduleCounts, nextWaiting, nowItems, openBlockers, stateGroups } from "./boardSelectors";

function run(number: number, label: RunLabel, minutes: number, over: Partial<PhoneRun> = {}): PhoneRun {
  return onlyRun({
    id: `run-${number}`, ticketId: demoId(number), agent: "claude", label, chat: true, otherMac: null,
    since: new Date(Date.now() - minutes * 60_000).toISOString(), ...over,
  });
}

const board = (...runs: PhoneRun[]) =>
  demoBoard(DEMO_MODULES, demoTickets(), new Map(runs.map((one) => [one.ticketId, one])));

const keys = (tickets: readonly { key: string }[]) => tickets.map((ticket) => ticket.key);

describe("Now", () => {
  it("puts the longest wait first, then failed, result, starting and working", () => {
    const items = nowItems(
      board(
        run(951, "working", 90), run(716, "starting", 0), run(806, "result", 40),
        run(721, "failed", 1), run(720, "permission", 3), run(949, "question", 2),
      ),
      null,
    );
    expect(items.map((item) => item.run.label)).toEqual([
      "permission", "question", "failed", "result", "starting", "working",
    ]);
  });

  it("keeps to one module when one is open", () => {
    const items = nowItems(board(run(951, "working", 9), run(720, "permission", 3)), "ph");
    expect(items.map((item) => item.ticket.key)).toEqual(["TKT-720"]);
  });

  it("calls only a failure or a result earlier, once it is a day old", () => {
    const day = 24 * 60;
    expect((["question", "permission", "failed", "result", "starting", "working"] as const)
      .filter((label) => isEarlier(run(720, label, day + 1)))).toEqual(["failed", "result"]);
    expect(isEarlier(run(720, "failed", day - 1))).toBe(false);
  });

  it("offers the next one this phone can answer, not one on another Mac or in a terminal", () => {
    const busy = board(
      run(949, "question", 30),
      run(951, "question", 20, { otherMac: "MacBook" }),
      run(804, "question", 15, { chat: false }),
      run(720, "permission", 5),
    );
    expect(nextWaiting(busy, demoId(949))?.key).toBe("TKT-720");
    expect(nextWaiting(board(run(949, "question", 1)), demoId(949))).toBeNull();
  });
});

describe("a module's tickets", () => {
  it("lists sub-tickets under their parent, and every finished ticket", () => {
    const groups = stateGroups(board(), "re");
    expect(groups.map(({ state, tickets }) => [state.name, keys(tickets)])).toEqual([
      ["Ideas", ["TKT-716"]],
      ["Spec", ["TKT-915"]],
      ["Review", ["TKT-949"]],
      ["Done", ["TKT-952"]],
    ]);
  });

  it("lists an open sub-ticket by itself once its parent is finished", () => {
    const tickets = demoTickets().map((ticket) =>
      ticket.key === "TKT-801" ? { ...ticket, stateId: "done" } : ticket,
    );
    const groups = stateGroups(demoBoard(DEMO_MODULES, tickets, new Map()), "sh");
    expect(keys(groups[0].tickets)).toEqual(["TKT-803", "TKT-804", "TKT-805"]);
  });

  it("counts open, active and waiting tickets for the tabs and rows", () => {
    const counts = moduleCounts(board(run(949, "question", 1), run(951, "working", 1)));
    expect(counts.get("re")).toEqual({ open: 5, active: 2, waiting: 1 });
    expect(counts.get("ph")).toEqual({ open: 2, active: 0, waiting: 0 });
    const old = moduleCounts(board(run(949, "failed", 3000), run(951, "working", 3000)));
    expect(old.get("re")).toEqual({ open: 5, active: 1, waiting: 0 });
  });

  it("names only the blockers that are still open", () => {
    const { ticketById } = board();
    expect(keys(openBlockers(board(), ticketById.get(demoId(805))!))).toEqual(["TKT-804"]);
    const done = demoTickets().map((ticket) =>
      ticket.key === "TKT-804" ? { ...ticket, stateId: "done" } : ticket,
    );
    const after = demoBoard(DEMO_MODULES, done, new Map());
    expect(openBlockers(after, after.ticketById.get(demoId(805))!)).toEqual([]);
  });
});
