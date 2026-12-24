import { describe, expect, it } from "vitest";

import { FIRST_PLACE, goBack, homeAt, openPlace, selectModule, type Place } from "./navigationStack";

const agent = (ticketId: string): Place => ({ screen: "agent", ticketId });
const ticket = (ticketId: string): Place => ({ screen: "ticket", ticketId });

describe("the way back", () => {
  it("goes from an agent to its ticket and back without growing", () => {
    const atAgent = openPlace(FIRST_PLACE, agent("a"));
    const atTicket = openPlace(atAgent, ticket("a"));
    expect(atTicket.trail).toHaveLength(2);
    expect(openPlace(atTicket, agent("a"))).toEqual(atAgent);
  });

  it("goes from a sub-ticket to its parent and back without growing", () => {
    const parent = openPlace(FIRST_PLACE, ticket("parent"));
    const child = openPlace(parent, ticket("child"));
    expect(openPlace(child, ticket("parent"))).toEqual(parent);
  });

  it("replaces the current agent with the next one, so Back skips it", () => {
    const next = openPlace(openPlace(FIRST_PLACE, agent("a")), agent("b"), { replace: true });
    expect(next.place).toEqual(agent("b"));
    expect(goBack(next)).toEqual(FIRST_PLACE);
  });

  it("keeps the first screen below a replacement, so there is a way back", () => {
    const first = homeAt("m");
    expect(goBack(openPlace(first, agent("a"), { replace: true }))).toEqual(first);
  });

  it("does not leave two of the same screen when a replacement is already below", () => {
    const deep = openPlace(openPlace(FIRST_PLACE, agent("a")), agent("b"));
    expect(openPlace(deep, agent("a"), { replace: true })).toEqual(openPlace(FIRST_PLACE, agent("a")));
  });

  it("returns to the module it came from", () => {
    const module = selectModule(FIRST_PLACE, "m");
    expect(module.trail).toEqual([]);
    expect(goBack(openPlace(module, ticket("a")))).toEqual(module);
  });

  it("has nowhere to go from the first screen", () => {
    expect(goBack(FIRST_PLACE)).toBe(FIRST_PLACE);
    expect(homeAt("m").trail).toEqual([]);
  });
});
