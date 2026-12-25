import { describe, expect, it } from "vitest";

import { DEMO_MODULES, demoBoard, demoId, demoTickets, type DemoTicket } from "../../demo/demoTickets";
import { nextMove } from "./nextMove";
import { ticketOrder } from "./ticketOrder";
import { withDescendants, withWaiters } from "./ticketRelations";

const board = (tickets: DemoTicket[] = demoTickets()) => demoBoard(DEMO_MODULES, tickets, new Map());
const ticket = (number: number, over: Partial<DemoTicket> = {}): DemoTicket => ({
  id: demoId(number), key: `TKT-${number}`, name: "", stateId: "ideas", typeId: "story",
  moduleId: "re", parentId: null, blockedBy: [], description: "", ...over,
});

describe("the place of a ticket in its list", () => {
  const four = [ticket(1), ticket(2), ticket(3), ticket(4), ticket(5, { stateId: "spec" })];
  const orderOf = (number: number) => {
    const all = board(four);
    return ticketOrder(all, all.ticketById.get(demoId(number))!);
  };

  it("moves between the rows of its state", () => {
    expect(orderOf(3)).toEqual({
      at: 3,
      count: 4,
      top: { beforeId: null, afterId: demoId(1) },
      up: { beforeId: demoId(1), afterId: demoId(2) },
      down: { beforeId: demoId(4), afterId: null },
    });
    expect(orderOf(2).up).toEqual({ beforeId: null, afterId: demoId(1) });
  });

  it("goes nowhere past either end", () => {
    expect(orderOf(1)).toMatchObject({ top: null, up: null });
    expect(orderOf(4).down).toBeNull();
    expect(orderOf(5)).toMatchObject({ at: 1, count: 1, up: null, down: null });
  });

  it("is among its parent's sub-tickets for a sub-ticket", () => {
    const all = board();
    expect(ticketOrder(all, all.ticketById.get(demoId(804))!)).toMatchObject({
      at: 2, count: 3, up: { beforeId: null, afterId: demoId(803) },
    });
  });
});

describe("tickets that cannot be chosen", () => {
  it("knows what is below a ticket, and what waits for it however far on", () => {
    const all = board([
      ticket(1), ticket(2, { parentId: demoId(1) }), ticket(3, { parentId: demoId(2) }),
      ticket(4, { blockedBy: [demoId(1)] }), ticket(5, { blockedBy: [demoId(4)] }), ticket(6),
    ]);
    expect([...withDescendants(all, demoId(1))]).toEqual([demoId(1), demoId(2), demoId(3)]);
    expect([...withWaiters(all, demoId(1))]).toEqual([demoId(1), demoId(4), demoId(5)]);
  });

  it("ends on a loop that is already there", () => {
    const all = board([ticket(1, { blockedBy: [demoId(2)] }), ticket(2, { blockedBy: [demoId(1)] })]);
    expect(withWaiters(all, demoId(1)).size).toBe(2);
  });
});

describe("the next move", () => {
  const all = board([ticket(1, { stateId: "implement" })]);
  const option = (id: string, blocked: string | null = null) =>
    ({ state: all.stateById.get(id)!, current: false, blocked, arrival: null });
  const next = (...options: ReturnType<typeof option>[]) =>
    nextMove(all, all.tickets[0]!, options)?.state.id ?? null;

  it("is the first later state the workflow allows", () => {
    expect(next(option("spec"), option("review", "No."), option("done"))).toBe("done");
  });

  it("is never going back, and never cancelling", () => {
    expect(next(option("spec"), option("cancelled"))).toBeNull();
  });
});
