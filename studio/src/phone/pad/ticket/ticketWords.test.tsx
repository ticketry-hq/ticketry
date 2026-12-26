import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { openOnIpad, region } from "./testing/openOnIpad";

afterEach(() => vi.unstubAllGlobals());

const box = (name: string) => screen.getByRole("textbox", { name });
const write = (name: string, value: string) => fireEvent.change(box(name), { target: { value } });
const ticketOf = (mac: DemoMac, number: number) => mac.read().tickets.find(({ id }) => id === `t-${number}`)!;
const onMac = (mac: DemoMac, number: number, change: { name?: string; description?: string }) => act(() => mac.change({
  tickets: mac.read().tickets.map((one) => one.id === `t-${number}` ? { ...one, ...change } : one),
}));
const refuse = (mac: DemoMac) => { mac.situation.ticket = "refuses"; };

describe("the title", () => {
  it("is changed in place, and focus goes back to the pencil", async () => {
    const { mac } = await openOnIpad(803);
    tap(button("Edit title"));
    expect(box("Title")).toHaveFocus();
    write("Title", "  Read every aisle ");
    tap(button("Save"));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Read every aisle"));
    expect(ticketOf(mac, 803).name).toBe("Read every aisle");
    await waitFor(() => expect(button("Edit title")).toHaveFocus());
  });

  it("keeps what was typed when the Mac does not answer, and Escape throws it away", async () => {
    const { mac } = await openOnIpad(803, refuse);
    tap(button("Edit title"));
    write("Title", "Another name");
    tap(button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Your Mac did not answer. It may have worked/);
    expect(box("Title")).toHaveValue("Another name");
    fireEvent.keyDown(box("Title"), { key: "Escape" });
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Read the aisle of each item");
    expect(ticketOf(mac, 803).name).toBe("Read the aisle of each item");
  });

  it("says when it changed on the Mac meanwhile", async () => {
    const { mac } = await openOnIpad(803);
    tap(button("Edit title"));
    write("Title", "Mine");
    onMac(mac, 803, { name: "Theirs" });
    expect(screen.getByText("On your Mac it is now “Theirs”. Save keeps yours.")).toBeVisible();
  });
});

describe("the description", () => {
  const before = "Fall back to the last aisle when one is missing.";
  const edit = async (text: string) => {
    tap(region("Description").getByRole("button", { name: "Edit" }));
    expect(box("Description")).toHaveFocus();
    write("Description", text);
  };

  it("is written, looked at and saved", async () => {
    const { mac } = await openOnIpad(803);
    await edit("Ask **first**");
    tap(button("Preview"));
    expect(within(region("Preview").getByText("first").parentElement!).getByText("first").tagName).toBe("STRONG");
    expect(ticketOf(mac, 803).description).toBe(before);
    tap(button("Save"));
    await waitFor(() => expect(ticketOf(mac, 803).description).toBe("Ask **first**"));
    expect(await screen.findByRole("region", { name: "Description" })).toHaveTextContent("Ask first");
    expect(screen.queryByText(/did not save it/)).toBeNull();
  });

  it("stays a draft when the editor closes, and can be picked up or thrown away", async () => {
    const { mac } = await openOnIpad(803);
    await edit("Half a tho");
    tap(button("Close"));
    expect(screen.getByText("You changed this and did not save it. Your words are kept on this device.")).toBeVisible();
    tap(button("Continue editing"));
    expect(box("Description")).toHaveValue("Half a tho");
    tap(button("Discard…"));
    expect(button("Keep it")).toHaveFocus();
    tap(button("Keep it"));
    await waitFor(() => expect(button("Discard…")).toHaveFocus());
    tap(button("Discard…"));
    tap(button("Throw away"));
    expect(region("Description").getByRole("button", { name: "Edit" })).toBeVisible();
    expect(ticketOf(mac, 803).description).toBe(before);
  });

  it("is still being written after a turn to a narrow window and back", async () => {
    await openOnIpad(803);
    await edit("In the middle");
    act(() => setWindowWidth(390));
    expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull();
    act(() => setWindowWidth(SIDEWAYS));
    await waitFor(() => expect(box("Description")).toHaveValue("In the middle"));
  });

  it.each([
    ["Keep mine", "Mine"],
    ["Take the Mac’s", "Theirs"],
  ])("shows both when the Mac's changed meanwhile: %s", async (choice, stays) => {
    const { mac } = await openOnIpad(803);
    await edit("Mine");
    onMac(mac, 803, { description: "Theirs" });
    tap(button("Save"));
    expect(await screen.findByRole("heading", { name: "Description changed on your Mac while you were editing." }))
      .toHaveFocus();
    expect(region("Yours").getByText("Mine")).toBeVisible();
    expect(region("On your Mac").getByText("Theirs")).toBeVisible();
    expect(ticketOf(mac, 803).description).toBe("Theirs");
    tap(button(choice));
    await waitFor(() => expect(region("Description").getByText(stays)).toBeVisible());
    expect(ticketOf(mac, 803).description).toBe(stays);
  });

  it("keeps the words when it is not saved, and offers another try", async () => {
    const { mac } = await openOnIpad(803, refuse);
    await edit("Mine");
    tap(button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent(/did not answer/);
    tap(button("Try again"));
    await waitFor(() => expect(ticketOf(mac, 803).description).toBe("Mine"));
  });

  it("cannot be saved while the Mac is away, but goes on", async () => {
    const { mac } = await openOnIpad(803);
    await edit("Mine");
    act(() => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
    expect(button("Save")).toBeDisabled();
    write("Description", "Mine and more");
    expect(screen.getByText("Your Mac is offline. Your words are kept here until it is back.")).toBeVisible();
    expect(button("Edit title")).toBeDisabled();
    expect(button("Actions for TKT-803")).toBeEnabled();
  });
});
