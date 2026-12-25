import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, tap } from "../../demo/renderDemoPhone";
import { drawDiffsInTests } from "../demo/changes/drawDiffsInTests";
import { openOnIpad, openPanel, region } from "./testing/openOnIpad";

afterEach(() => vi.unstubAllGlobals());

const ticketOf = (mac: DemoMac, number: number) => mac.read().tickets.find(({ id }) => id === `t-${number}`);
const actions = (number: number) =>
  openPanel(() => button(`Actions for TKT-${number}`), `Actions for TKT-${number}`);
const from = async (number: number, row: RegExp, name: string) => {
  const sheet = await actions(number);
  return openPanel(() => sheet.getByRole("button", { name: row }), name);
};
const gone = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("the next state", () => {
  it("is one press away and says what it does to the agent", async () => {
    const { mac } = await openOnIpad(949);
    expect(button("Move from Review")).toBeVisible();
    tap(button("Move to Done Stops Claude"));
    await waitFor(() => expect(ticketOf(mac, 949)!.stateId).toBe("done"));
    expect(mac.calls).toMatchObject([{ action: "move", input: { ticketId: "t-949", stateId: "done" } }]);
    expect(screen.queryByRole("button", { name: /^Move to/ })).toBeNull();
  });

  it("starts the agent of that state", async () => {
    await openOnIpad(803);
    expect(button("Move to Review Starts Claude")).toBeEnabled();
  });
});

describe("the actions", () => {
  it("change the type", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await from(803, /^Change type/, "Type of TKT-803");
    tap(sheet.getByRole("button", { name: "Bug" }));
    await waitFor(() => expect(ticketOf(mac, 803)!.typeId).toBe("bug"));
    await gone();
  });

  it("change the parent, or put the ticket at the top of a module", async () => {
    const { mac } = await openOnIpad(803);
    let sheet = await from(803, /^Change parent/, "Parent of TKT-803");
    expect(sheet.getByRole("button", { name: /TKT-803.*the ticket itself/ })).toBeDisabled();
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "949" } });
    tap(sheet.getByRole("button", { name: /TKT-949/ }));
    await waitFor(() => expect(ticketOf(mac, 803)).toMatchObject({ parentId: "t-949", moduleId: "re" }));
    await gone();
    sheet = await from(803, /^Change parent/, "Parent of TKT-803");
    tap(sheet.getByRole("button", { name: /^Timers/ }));
    await waitFor(() => expect(ticketOf(mac, 803)).toMatchObject({ parentId: null, moduleId: "ti" }));
  });

  it("move it in its list, again and again", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await actions(803);
    const before = sheet.getByRole("status").textContent!;
    expect(before).toMatch(/^Number 1 of \d under TKT-801$/);
    expect(sheet.getByRole("button", { name: "Move up" })).toBeDisabled();
    tap(sheet.getByRole("button", { name: "Move down" }));
    await waitFor(() => expect(sheet.getByRole("status")).toHaveTextContent(/^Number 2/));
    const toTop = sheet.getByRole("button", { name: "Move to top" });
    await waitFor(() => expect(toTop).not.toHaveAttribute("aria-disabled"));
    tap(toTop);
    await waitFor(() => expect(sheet.getByRole("status")).toHaveTextContent(before));
    expect(mac.read().tickets.filter(({ parentId }) => parentId === "t-801")[0]!.id).toBe("t-803");
  });

  it("delete only after a question whose Cancel has the focus", async () => {
    const { mac } = await openOnIpad(716);
    let sheet = await from(716, /^Delete/, "Delete TKT-716?");
    const cancel = sheet.getByRole("button", { name: "Cancel" });
    await waitFor(() => expect(cancel).toHaveFocus());
    tap(cancel);
    await gone();
    expect(ticketOf(mac, 716)).toBeDefined();
    sheet = await from(716, /^Delete/, "Delete TKT-716?");
    tap(sheet.getByRole("button", { name: "Delete" }));
    expect(sheet.queryByRole("button", { name: "Cancel" })).toBeNull();
    await waitFor(() => expect(ticketOf(mac, 716)).toBeUndefined());
    expect(await screen.findByText("TKT-716 is deleted")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Actions for TKT-716" })).toBeNull());
  });

  it("do not delete one with sub-tickets", async () => {
    await openOnIpad(949);
    const sheet = await actions(949);
    expect(sheet.getByRole("button", { name: /^Delete…\s*It has sub-tickets/ })).toBeDisabled();
  });
});

describe("what belongs to the ticket", () => {
  it("gets a sub-ticket, and keeps its name until the Mac took it", async () => {
    const { mac } = await openOnIpad(803, (demo) => { demo.situation.ticket = "refuses"; });
    const sheet = await openPanel(() => button("Add a sub-ticket"), "New sub-ticket of TKT-803");
    expect(sheet.getByRole("combobox", { name: "Type" })).toHaveDisplayValue("Implementation");
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "Try the freezer" } });
    tap(sheet.getByRole("button", { name: "Add" }));
    expect(await sheet.findByRole("alert")).toBeVisible();
    expect(sheet.getByRole("textbox")).toHaveValue("Try the freezer");
    tap(sheet.getByRole("button", { name: "Try again" }));
    const row = await region("Sub-tickets").findByRole("button", { name: /^Try the freezer/ });
    expect(mac.read().tickets.filter(({ parentId }) => parentId === "t-803")).toHaveLength(1);
    tap(row);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Try the freezer"));
  });

  it("waits for a ticket, and stops waiting", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await openPanel(() => button("Add a ticket to wait for"), "What does TKT-803 wait for?");
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "640" } });
    tap(sheet.getByRole("button", { name: /TKT-640/ }));
    tap(await screen.findByRole("button", { name: "Stop waiting for TKT-640" }));
    await waitFor(() => expect(ticketOf(mac, 803)!.blockedBy).toEqual([]));
    expect(region("Waits for").getByText("Nothing. It can start any time.")).toBeVisible();
  });

  it("does not offer one that already waits for it", async () => {
    await openOnIpad(803, (mac) => mac.change({
      tickets: mac.read().tickets.map((one) => one.id === "t-640" ? { ...one, blockedBy: ["t-803"] } : one),
    }));
    const sheet = await openPanel(() => button("Add a ticket to wait for"), "What does TKT-803 wait for?");
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "640" } });
    expect(sheet.getByRole("button", { name: /TKT-640/ })).toBeDisabled();
  });

  it("has findings in Review, which open their file or are cancelled after a question", async () => {
    drawDiffsInTests();
    const { mac } = await openOnIpad(949);
    const findings = region("Review findings");
    expect(findings.getByText("2 fixes queued")).toBeVisible();
    expect(findings.getByText("src/screens/cookbook-tabs/CookbookPicker.tsx:88-90")).toBeVisible();
    const sheet = await openPanel(() => button("Cancel TKT-953"), "Cancel TKT-953?");
    const keep = sheet.getByRole("button", { name: "Keep it" });
    await waitFor(() => expect(keep).toHaveFocus());
    tap(keep);
    await gone();
    expect(ticketOf(mac, 953)!.stateId).toBe("implement");
    const again = await openPanel(() => button("Cancel TKT-953"), "Cancel TKT-953?");
    tap(again.getByRole("button", { name: "Cancel this finding" }));
    expect(again.queryByRole("button", { name: "Keep it" })).toBeNull();
    await waitFor(() => expect(ticketOf(mac, 953)!.stateId).toBe("cancelled"));
    await gone();
    tap(button("Open the file of TKT-951"));
    expect(await screen.findByRole("region", { name: /^Changes in .*useReopenCookbook.ts$/ })).toBeVisible();
  });

  it("tells who moved it", async () => {
    await openOnIpad(803);
    const line = region("History").getByText("Moved from Tickets to Implement").closest("li")!;
    expect(within(line).getByText(/^Sam on Studio Mac/)).toBeVisible();
  });
});
