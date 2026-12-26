import { describe, expect, it } from "vitest";

import {
  closeNow, goBack, inModule, isNowOpen, moduleInTrail, openNow, openPlace, pickInNow, placeBeforeNow, showInstead,
  type Place,
} from "./navigationStack";

const ticket = (ticketId: string, documentId?: string): Place => ({ screen: "ticket", ticketId, ...(documentId && { documentId }) });
const agent = (ticketId: string): Place => ({ screen: "agent", ticketId });
const reading = inModule("m", ticket("a", "SPEC.md"));

describe("a visit to Now", () => {
  it("comes back to the same document through any number of rows", () => {
    let state = openNow(reading, agent("x"));
    for (const id of ["y", "z", "x"]) state = pickInNow(state, agent(id));
    expect(placeBeforeNow(state)).toEqual(reading.place);
    expect(closeNow(state)).toEqual(reading);
    expect(goBack(state)).toEqual(reading);
  });

  it("opens empty when nothing waits, and closes the same way", () => {
    const empty = openNow(reading, null);
    expect(empty.place).toEqual({ screen: "now" });
    expect(isNowOpen(empty)).toBe(true);
    expect(closeNow(empty)).toEqual(reading);
  });

  it("stays one visit when it is opened again on the next agent", () => {
    const next = openNow(openNow(reading, agent("x")), agent("y"));
    expect(next.place).toEqual(agent("y"));
    expect(closeNow(next)).toEqual(reading);
  });

  it("can go deeper from a row and come back to the row first", () => {
    const row = openNow(reading, agent("x"));
    const deeper = openPlace(row, ticket("parent"));
    expect(goBack(deeper)).toEqual(row);
    expect(closeNow(deeper)).toEqual(reading);
  });

  it("treats the place it was opened from as a new step, so the visit is not lost", () => {
    const row = openNow(reading, agent("x"));
    expect(isNowOpen(openPlace(row, reading.place))).toBe(true);
  });
});

describe("a module's work area", () => {
  it("has the module as the one way back", () => {
    expect(goBack(reading).place).toEqual({ screen: "home", moduleId: "m" });
    expect(moduleInTrail(reading)).toBe("m");
  });

  it("changes tabs without a step", () => {
    const tab = showInstead(reading, ticket("a"));
    expect(tab.trail).toEqual(reading.trail);
    expect(showInstead(tab, ticket("a"))).toBe(tab);
  });
});
