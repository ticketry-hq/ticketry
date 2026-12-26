import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { manyTickets } from "../demo/demoTickets";
import { button, renderDemoPhone, rows, tap } from "../demo/renderDemoPhone";

describe("home", () => {
  it("shows what needs the person first, then the modules", () => {
    const { container } = renderDemoPhone();
    expect(rows(container)).toEqual([
      "Add a searchable cookbook picker | TKT-949 · Recipes · 6m | Question",
      "Check photos load on a slow network | TKT-720 · Photos · 1m | Permission",
      "Write the photo tips | TKT-721 · Photos · 9m | Failed",
      "Compare two ways to merge shopping lists | TKT-806 · Shopping · 2m | Check result",
      "Share the steps that reopen a cookbook | TKT-951 · Recipes · 12m | Working",
      "Recipes | 5 open · 2 active | ",
      "Shopping | 5 open · 1 active | ",
      "Timers | 1 open | ",
      "Photos | 2 open · 2 active | ",
    ]);
    expect(button(/^All/)).toHaveTextContent("All2");
    expect(button(/^Recipes 1 waiting/)).toBeVisible();
  });

  it("shows one module by state, with finished work folded until asked for", () => {
    renderDemoPhone();
    tap(button(/^Recipes 1/));
    expect(button(/^Ideas/)).toHaveAttribute("aria-expanded", "true");
    expect(button(/^Done/)).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("Create a cookbook from the picker")).toBeNull();
    tap(button(/^Done/));
    expect(screen.getByText("Create a cookbook from the picker")).toBeVisible();
  });

  it("draws a long state a piece at a time", () => {
    const { container } = renderDemoPhone({ screen: "home", moduleId: "re" }, (mac) =>
      mac.change(manyTickets()),
    );
    const before = rows(container).length;
    tap(button(/^Done/));
    expect(rows(container)).toHaveLength(before + 40);
    tap(screen.getAllByRole("button", { name: /^Show more/ }).at(-1)!);
    expect(rows(container)).toHaveLength(before + 140);
  });

  it("opens the agent of a live ticket and the details of an idle one", async () => {
    renderDemoPhone({ screen: "home", moduleId: "re" });
    tap(button(/^Share the steps that reopen a cookbook/));
    expect(await screen.findByLabelText("Message Claude")).toBeVisible();
    tap(button("Back"));
    tap(await screen.findByRole("button", { name: /^Suggest a dinner/ }));
    expect(await screen.findByRole("button", { name: "Start…" })).toBeVisible();
  });

  it("steps back with Escape: the sheet, then the screen", async () => {
    renderDemoPhone({ screen: "ticket", ticketId: "t-716" });
    tap(button("Start…"));
    expect(screen.getByRole("dialog")).toBeVisible();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(button("Start…")).toHaveFocus();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(await screen.findByRole("navigation", { name: "Modules" })).toBeVisible();
  });
});

describe("offline", () => {
  const goOffline = (mac: ReturnType<typeof renderDemoPhone>["mac"]) => {
    const since = new Date();
    since.setHours(9, 38, 0, 0);
    mac.change({ connection: { state: "offline", since: since.toISOString() } });
  };

  it("stays readable and says since when, with every change locked", async () => {
    const { mac } = renderDemoPhone({ screen: "home", moduleId: "re" });
    expect(screen.queryByText(/Mac offline/)).toBeNull();
    act(() => goOffline(mac));
    expect(screen.getByText("Mac offline. Read only, from 9:38 AM")).toBeVisible();
    expect(button("Start TKT-716")).toBeDisabled();
    tap(button("Add or search"));
    expect(button(/New idea needs your Mac/)).toBeDisabled();
    expect(button("Search tickets")).toBeEnabled();
    fireEvent.keyDown(document.body, { key: "Escape" });
    tap(button(/^Suggest a dinner/));
    expect(await screen.findByRole("button", { name: "Start…" })).toBeDisabled();
    expect(button("Move from Ideas")).toBeDisabled();
    act(() => mac.change({ connection: { state: "live" } }));
    expect(button("Start…")).toBeEnabled();
  });

  it("keeps a chat that is already open, and locks its reply box", () => {
    const { mac } = renderDemoPhone({ screen: "agent", ticketId: "t-951" });
    act(() => goOffline(mac));
    expect(screen.getByText("Ran bun run test tabs", { exact: false })).toBeVisible();
    expect(screen.getByPlaceholderText("Your Mac is offline")).toBeDisabled();
    expect(button("Stop agent")).toBeDisabled();
  });

  it("says where the output is when the chat was never read", () => {
    renderDemoPhone({ screen: "agent", ticketId: "t-951" }, goOffline);
    expect(screen.getByText(/Agent output stays on your Mac/)).toBeVisible();
  });
});

describe("search", () => {
  it("keeps the words when a result is opened and left again", async () => {
    renderDemoPhone();
    tap(button("Add or search"));
    tap(button("Search tickets"));
    const box = await screen.findByLabelText("Search all tickets");
    expect(box).toHaveFocus();
    fireEvent.change(box, { target: { value: "80" } });
    tap(button(/^Sort the list by shop aisle/));
    tap(await screen.findByRole("button", { name: "Back" }));
    await waitFor(() => expect(screen.getByLabelText("Search all tickets")).toHaveValue("80"));
  });

  it("offers words nobody used as a new idea", () => {
    renderDemoPhone({ screen: "search" });
    fireEvent.change(screen.getByLabelText("Search all tickets"), {
      target: { value: "Quarterly budget" },
    });
    expect(screen.getByText("No tickets match “Quarterly budget”.")).toBeVisible();
    tap(button("Save it as a new idea"));
    expect(screen.getByLabelText("Idea")).toHaveValue("Quarterly budget");
  });

  it("does not write over an idea that was kept", () => {
    renderDemoPhone({ screen: "search" });
    const search = (value: string) =>
      fireEvent.change(screen.getByLabelText("Search all tickets"), { target: { value } });
    search("Quarterly budget");
    tap(button("Save it as a new idea"));
    fireEvent.change(screen.getByLabelText("Details"), { target: { value: "By month" } });
    tap(button("Close"));
    search("Annual budget");
    tap(button("Finish your kept idea first"));
    expect(screen.getByLabelText("Idea")).toHaveValue("Quarterly budget");
    expect(screen.getByLabelText("Details")).toHaveValue("By month");
  });
});
