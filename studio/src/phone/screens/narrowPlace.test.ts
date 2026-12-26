import { expect, it } from "vitest";

import type { PhoneBoard } from "../data/phoneData";
import { narrowPlace } from "./NarrowLayout";

const board = { runByTicket: new Map([["t", { id: "shown" }]]) } as unknown as PhoneBoard;

it("shows the nearest screen a phone has", () => {
  const ticket = { screen: "ticket", ticketId: "t" } as const;
  expect(narrowPlace(board, { screen: "now" })).toEqual({ screen: "home", moduleId: null });
  expect(narrowPlace(board, { ...ticket, documentId: "SPEC.md" })).toEqual(ticket);
  expect(narrowPlace(board, { screen: "agent", ticketId: "t", runId: "shown" })).toEqual({ screen: "agent", ticketId: "t" });
  expect(narrowPlace(board, { screen: "agent", ticketId: "t", runId: "other" })).toEqual(ticket);
  expect(narrowPlace(board, { screen: "changes", moduleId: "m", ticketId: "t", file: "a.ts" })).toEqual(ticket);
  expect(narrowPlace(board, { screen: "changes", moduleId: "m", ticketId: null })).toEqual({ screen: "home", moduleId: "m" });
  const same = { screen: "conversation", runId: "r" } as const;
  expect(narrowPlace(board, same)).toBe(same);
});
