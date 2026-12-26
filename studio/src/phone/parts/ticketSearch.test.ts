import { describe, expect, it } from "vitest";

import { demoTickets, manyTickets } from "../demo/demoTickets";
import { searchTickets } from "./ticketSearch";

const found = (query: string) => {
  const { tickets, similarOnly } = searchTickets(demoTickets(), query);
  return { keys: tickets.map((ticket) => ticket.key), similarOnly };
};

describe("search", () => {
  it("finds a number with or without its prefix, the exact one first", () => {
    expect(found("949").keys).toEqual(["TKT-949"]);
    expect(found("tkt-80").keys).toEqual(["TKT-801", "TKT-803", "TKT-804", "TKT-805", "TKT-806"]);
    const many = manyTickets().tickets;
    expect(searchTickets(many, "1000").tickets[0].key).toBe("TKT-1000");
  });

  it("finds words in any order", () => {
    expect(found("aisle read").keys).toEqual(["TKT-803"]);
  });

  it("says so when only the letters match", () => {
    expect(found("ckbk pckr")).toEqual({ keys: ["TKT-949", "TKT-952"], similarOnly: true });
  });

  it("finds nothing for words no ticket has", () => {
    expect(found("quarterly budget")).toEqual({ keys: [], similarOnly: false });
  });
});
