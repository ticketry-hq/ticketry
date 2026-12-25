import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

async function open(documentId?: string, arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone({ screen: "ticket", ticketId: "t-915", ...(documentId ? { documentId } : {}) }, arrange);
  await screen.findByRole("navigation", { name: "Parts of TKT-915" });
  return phone;
}
const situation = (documents: string) => (mac: DemoMac) => { mac.situation.documents = documents; };
const goOffline = (mac: DemoMac) => mac.change({ connection: { state: "offline", since: "2026-08-22T09:00:00Z" } });
const tabs = () => screen.getByRole("navigation", { name: "Parts of TKT-915" });
const tab = (name: string) => within(tabs()).getByRole("button", { name });
const region = (name: string) => within(screen.getByRole("region", { name }));
const frames = () => [...document.querySelectorAll("iframe")];
const box = () => screen.findByRole<HTMLTextAreaElement>("textbox", { name: "notes/cooks.md" });
const type = async (value: string) => fireEvent.change(await box(), { target: { value } });

describe("documents", () => {
  it("are tabs and rows of Details, and open formatted", async () => {
    await open();
    expect(within(tabs()).getAllByRole("button").slice(0, 4).map((one) => one.textContent))
      .toEqual(["Details", "SPEC", "rounding", "cooks"]);
    tap(region("Documents").getByRole("button", { name: /SPEC\.md/ }));
    expect(await screen.findByRole("heading", { name: "How servings are rounded" })).toBeVisible();
    expect(tab("SPEC")).toHaveAttribute("aria-current", "true");
    expect(within(screen.getByRole("main")).getByRole("table")).toBeVisible();
  });

  it("keep their place while the person looks elsewhere", async () => {
    await open("doc-spec");
    await screen.findByRole("heading", { name: "How servings are rounded" });
    screen.getByRole("main").scrollTop = 420;
    fireEvent.scroll(screen.getByRole("main"));
    tap(tab("Details"));
    expect(screen.queryByRole("heading", { name: "How servings are rounded" })).toBeNull();
    tap(tab("SPEC"));
    await screen.findByRole("heading", { name: "How servings are rounded" });
    expect(screen.getByRole("main").scrollTop).toBe(420);
  });

  it("say they need the Mac when it is away, and that a file is gone when it is", async () => {
    await open("doc-spec", (mac) => {
      situation("unread")(mac);
      goOffline(mac);
    });
    expect(await screen.findByText(/This document is not kept on this device\. It needs your Mac/)).toBeVisible();
    expect(button("Edit")).toBeDisabled();
  });

  it("that were deleted say so", async () => {
    await open("doc-that-was");
    expect(await screen.findByText("This document is no longer on your Mac.")).toBeVisible();
  });

  it("that were deleted while being edited keep the person's words until they are thrown away", async () => {
    localStorage.setItem("ticketry-phone.unsent:v2:demo", JSON.stringify({
      edits: { "document:doc-that-was": { text: "Only here", startedFrom: "Old", version: "1" } },
    }));
    await open("doc-that-was");
    expect(await screen.findByRole("textbox", { name: "Your unsaved words" })).toHaveValue("Only here");
    tap(button("Throw away"));
    expect(await screen.findByText("This document is no longer on your Mac.")).toBeVisible();
  });

  it("whose folder cannot be read say so", async () => {
    await open(undefined, situation("unreadable"));
    expect(region("Documents").getByText(/The documents did not load\. Your Mac could not read its folder\./)).toBeVisible();
    expect(region("Documents").getByRole("button", { name: "Try again" })).toBeVisible();
  });
});

describe("a design", () => {
  it("runs apart from the app, and its frame stays while the person looks elsewhere", async () => {
    await open("doc-design");
    await waitFor(() => expect(frames()).toHaveLength(1));
    const [frame] = frames();
    // Scripts, and nothing else: no origin, no way to the page around it.
    expect(frame).toHaveAttribute("sandbox", "allow-scripts");
    expect(screen.getByRole("main", { name: "rounding" })).toContainElement(frame!);

    tap(tab("SPEC"));
    await screen.findByRole("heading", { name: "How servings are rounded" });
    expect(frames()).toEqual([frame]);
    expect(frame!.parentElement).toHaveAttribute("inert");
    // Another ticket altogether, and back.
    tap(within(screen.getByRole("complementary")).getByRole("button", { name: /^Add a searchable/ }));
    expect(frames()).toEqual([frame]);
    tap(within(screen.getByRole("complementary")).getByRole("button", { name: /^Decide how servings/ }));
    tap(tab("rounding"));
    await waitFor(() => expect(frame!.parentElement).not.toHaveAttribute("inert"));
    expect(frames()).toEqual([frame]);
  });
});

describe("editing a Markdown document", () => {
  it("saves with Command-Return and shows the new words", async () => {
    await open("doc-notes");
    tap(await screen.findByRole("button", { name: "Edit" }));
    await type("Ask Mara again");
    fireEvent.keyDown(await box(), { key: "Enter", metaKey: true });
    await screen.findByRole("button", { name: "Edit" });
    expect(screen.getByText("Ask Mara again")).toBeVisible();
    expect(screen.queryByRole("textbox", { name: "notes/cooks.md" })).toBeNull();
  });

  it("keeps the words through another tab, a close and an offline Mac", async () => {
    const { mac } = await open("doc-notes");
    tap(await screen.findByRole("button", { name: "Edit" }));
    await type("Half a thought");
    tap(tab("Details"));
    tap(tab("cooks"));
    expect(await box()).toHaveValue("Half a thought");
    act(() => goOffline(mac));
    expect(button("Save")).toBeDisabled();
    tap(button("Close"));
    expect(screen.getByText("Not saved yet")).toBeVisible();
    tap(button("Continue editing"));
    expect(await box()).toHaveValue("Half a thought");
  });

  it("asks which text stays when the Mac's changed meanwhile", async () => {
    await open("doc-notes", situation("changed"));
    tap(await screen.findByRole("button", { name: "Edit" }));
    await type("My words");
    tap(button("Save"));
    tap(await screen.findByRole("button", { name: /Keep mine/ }));
    await screen.findByRole("button", { name: "Edit" });
    expect(screen.getByText("My words")).toBeVisible();
    expect(screen.queryByRole("textbox", { name: "notes/cooks.md" })).toBeNull();
  });

  it("says when it was not saved, with the words still there", async () => {
    await open("doc-notes", situation("refused"));
    tap(await screen.findByRole("button", { name: "Edit" }));
    await type("My words");
    tap(button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Your Mac could not write the file");
    expect(await box()).toHaveValue("My words");
  });
});

describe("attachments", () => {
  it("open in the app when it can show them, and are only named when it cannot", async () => {
    await open();
    tap(region("Attachments").getByRole("button", { name: /^sketch\.svg/ }));
    const sheet = within(await screen.findByRole("dialog", { name: "sketch.svg" }));
    expect(await sheet.findByRole("img", { name: "sketch.svg" })).toBeVisible();
    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    tap(region("Attachments").getByRole("button", { name: /^shopping-list\.txt/ }));
    expect(await screen.findByText(/187\.5 g flour/)).toBeVisible();
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Close" }));

    expect(region("Attachments").getByText("5.6 MB · Opens only on your Mac")).toBeVisible();
    expect(region("Attachments").queryByRole("button", { name: /^kitchen-scale\.step/ })).toBeNull();
  });

  it("are removed only after a question, and not while the Mac is away", async () => {
    const { mac } = await open();
    const remove = () => region("Attachments").getByRole("button", { name: "Remove sketch.svg…" });
    tap(remove());
    tap(await screen.findByRole("button", { name: "Keep it" }));
    tap(remove());
    tap(await screen.findByRole("button", { name: "Remove attachment" }));
    // It is under way now, so nothing is kept by leaving.
    expect(screen.queryByRole("button", { name: "Keep it" })).toBeNull();
    expect(await screen.findByText("Attachment removed")).toBeVisible();
    expect(screen.queryByText("sketch.svg")).toBeNull();
    act(() => goOffline(mac));
    expect(button("Remove shopping-list.txt…")).toBeDisabled();
  });
});
