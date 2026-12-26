import { beforeEach, describe, expect, it } from "vitest";

import type { PhoneBoard, PhoneModule } from "../data/phoneData";
import { createPadRecord, forgetPadRecord, openModules, withModule } from "./padRecord";

const module = (id: string) => ({ id, name: id }) as PhoneModule;
const [a, b, hidden] = ["a", "b", "hidden"].map(module) as [PhoneModule, PhoneModule, PhoneModule];
const board = { modules: [a, b], allModules: [a, hidden, b] } as unknown as PhoneBoard;
const names = (modules: readonly PhoneModule[]) => modules.map(({ id }) => id);

beforeEach(() => localStorage.clear());

describe("the modules open on this iPad", () => {
  it("start as the Mac's tabs, then are its own", () => {
    const store = createPadRecord("mac");
    expect(names(openModules(board, store.read()))).toEqual(["a", "b"]);
    store.update((record) => withModule(board, record, "a", false));
    store.update((record) => withModule(board, record, "hidden", true));
    expect(names(openModules(board, store.read()))).toEqual(["hidden", "b"]);
    // The Mac hides one of its own tabs; nothing changes here.
    expect(names(openModules({ ...board, modules: [a] }, store.read()))).toEqual(["hidden", "b"]);
  });

  it("can all be closed, which is not the same as never chosen", () => {
    const store = createPadRecord("mac");
    for (const id of ["a", "b"]) store.update((record) => withModule(board, record, id, false));
    expect(openModules(board, createPadRecord("mac").read())).toEqual([]);
  });

  it("skip a module the Mac no longer has", () => {
    const store = createPadRecord("mac");
    store.update(() => ({ open: ["gone", "b"] }));
    expect(names(openModules(board, store.read()))).toEqual(["b"]);
  });
});

describe("the record", () => {
  it("comes back after a restart, apart for each Mac, until this iPad leaves that Mac", () => {
    createPadRecord("mac").update(() => ({
      open: ["a"], lastModule: "a", columnHidden: true,
      places: { a: { screen: "ticket", ticketId: "t", documentId: "SPEC.md" } },
      steps: { a: [{ screen: "agent", ticketId: "s" }] },
      folded: { a: { done: false } },
    }));
    expect(createPadRecord("mac").read()).toEqual({
      open: ["a"], lastModule: "a", columnHidden: true,
      places: { a: { screen: "ticket", ticketId: "t", documentId: "SPEC.md" } },
      steps: { a: [{ screen: "agent", ticketId: "s" }] },
      folded: { a: { done: false } },
    });
    expect(createPadRecord("other").read().open).toBeNull();
    forgetPadRecord("mac");
    expect(createPadRecord("mac").read().open).toBeNull();
  });

  it("drops what it cannot read and keeps the rest", () => {
    for (const broken of ["not json", "[]", "7"]) {
      localStorage.setItem("ticketry.phone.ipad:v1:mac", broken);
      expect(createPadRecord("mac").read().open).toBeNull();
    }
    localStorage.setItem("ticketry.phone.ipad:v1:mac", JSON.stringify({
      open: ["a", 3], places: { a: { screen: "home" }, b: { screen: "conversation", runId: "r" }, c: { screen: "ticket" } },
      steps: { a: [{ screen: "now" }, { screen: "ticket", ticketId: "t" }], b: "none" },
      folded: { a: { done: "yes", ideas: true }, b: 4 },
    }));
    expect(createPadRecord("mac").read()).toEqual({
      open: ["a"], lastModule: null, columnHidden: false,
      places: { b: { screen: "conversation", runId: "r" } },
      steps: { a: [{ screen: "ticket", ticketId: "t" }] },
      folded: { a: { ideas: true }, b: {} },
    });
  });
});
