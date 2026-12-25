import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { arrangeEarlierRuns, arrangeSeveralChats } from "../../demo/pad/ticketScenarios";
import type { DemoMac } from "../../demo/demoMac";
import { button, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { openOnIpad, openPanel } from "./testing/openOnIpad";

afterEach(() => vi.unstubAllGlobals());

const agent = (number: number, runId?: string) =>
  ({ screen: "agent", ticketId: `t-${number}`, ...(runId && { runId }) }) as const;
const startSheet = (number: number, press = "Start…") => openPanel(() => button(press), `Start TKT-${number}`);
const tabs = (number: number) => within(screen.getByRole("navigation", { name: `Parts of TKT-${number}` }));
const tabNames = (number: number) => tabs(number).getAllByRole("button").map((tab) => tab.textContent);
const openTab = (number: number) =>
  tabs(number).getAllByRole("button").find((tab) => tab.getAttribute("aria-current") === "true")?.textContent;
const starts = (mac: DemoMac) => mac.calls.filter(({ action }) => action === "start").map(({ input }) => input);

describe("starting", () => {
  it("runs the stage as the model and with the words that were picked", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await startSheet(803);
    expect(sheet.getByRole("button", { name: /^Run Implement/ })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(sheet.getByRole("combobox", { name: "Model" }), { target: { value: "claude-sonnet-5" } });
    fireEvent.change(sheet.getByRole("combobox", { name: "Effort" }), { target: { value: "high" } });
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: " Mind the freezer. " } });
    tap(sheet.getByRole("button", { name: "Start Sonnet 5" }));
    await waitFor(() => expect(openTab(803)).toBe("Chat"));
    expect(starts(mac)).toEqual([{
      requestId: expect.any(String), ticketId: "t-803", agent: "claude",
      pick: {
        model: { provider: "claude", model: "claude-sonnet-5", reasoning: "high" },
        justChat: false, note: "Mind the freezer.",
      },
    }]);
  });

  it("only chats when asked to, and always where the state has no agent", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await startSheet(803);
    tap(sheet.getByRole("button", { name: /^Just chat/ }));
    tap(sheet.getByRole("button", { name: "Codex" }));
    tap(sheet.getByRole("button", { name: "Start Codex" }));
    await waitFor(() => expect(starts(mac)).toMatchObject([
      { agent: "codex", pick: { model: null, justChat: true, note: null } },
    ]));
  });

  it("tries again as the same start, so there is never a second agent", async () => {
    const { mac } = await openOnIpad(803, (demo) => demo.failNext("start", "Your Mac did not answer."));
    const sheet = await startSheet(803);
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "Mind the freezer." } });
    tap(sheet.getByRole("button", { name: "Start Claude" }));
    tap(await screen.findByRole("button", { name: "Retry" }));
    await waitFor(() => expect(mac.read().runs.get("t-803")).toBeDefined());
    const [first, second] = starts(mac);
    expect(second).toEqual(first);
  });

  it("runs open sub-tickets one at a time from Details", async () => {
    const { mac } = await openOnIpad(801);
    const sheet = await openPanel(() => button(/one at a time/), "Start TKT-801");
    tap(sheet.getByRole("button", { name: "Start 1 agent" }));
    await waitFor(() => expect(mac.calls).toMatchObject([{ action: "startGroup", input: { ticketId: "t-801" } }]));
  });

  it("puts another chat beside the first, and goes to it", async () => {
    const { mac } = await openOnIpad(951);
    const sheet = await startSheet(951, "Start another chat…");
    expect(sheet.getByText("Claude is on this ticket. Both will work on the same files.")).toBeVisible();
    tap(sheet.getByRole("button", { name: "Codex" }));
    tap(sheet.getByRole("button", { name: "Start Codex" }));
    await waitFor(() => expect(tabNames(951)).toEqual(["Details", "Claude", "Codex"]));
    await waitFor(() => expect(openTab(951)).toBe("Codex"));
    expect(starts(mac)).toHaveLength(1);
  });
});

describe("the Start sheet", () => {
  const chatWithCodex = async () => {
    const sheet = await startSheet(803);
    tap(sheet.getByRole("button", { name: /^Just chat/ }));
    tap(sheet.getByRole("button", { name: "Codex" }));
    fireEvent.change(sheet.getByRole("textbox"), { target: { value: "Which pan?" } });
    return sheet;
  };

  it("keeps the whole choice while the window is narrow, and drops it with the sheet", async () => {
    const { mac } = await openOnIpad(803);
    await chatWithCodex();
    act(() => setWindowWidth(390));
    expect(screen.queryByRole("dialog")).toBeNull();
    act(() => setWindowWidth(SIDEWAYS));
    let sheet = within(await screen.findByRole("dialog", { name: "Start TKT-803" }));
    expect(sheet.getByRole("button", { name: /^Just chat/ })).toHaveAttribute("aria-pressed", "true");
    expect(sheet.getByRole("button", { name: "Codex" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.keyDown(document.body, { key: "Escape" });
    sheet = await startSheet(803);
    expect(sheet.getByRole("button", { name: /^Run Implement/ })).toHaveAttribute("aria-pressed", "true");
    tap(sheet.getByRole("button", { name: /^Just chat/ }));
    tap(sheet.getByRole("button", { name: "Codex" }));
    act(() => setWindowWidth(390));
    act(() => setWindowWidth(SIDEWAYS));
    sheet = within(await screen.findByRole("dialog", { name: "Start TKT-803" }));
    tap(sheet.getByRole("button", { name: "Start Codex" }));
    await waitFor(() => expect(starts(mac)).toHaveLength(1));
    expect(starts(mac)[0]).toMatchObject({ agent: "codex", pick: { justChat: true, note: "Which pan?" } });
  });

  it("starts once with Command-Return, where Return alone adds a line", async () => {
    const { mac } = await openOnIpad(803);
    const sheet = await chatWithCodex();
    const box = sheet.getByRole("textbox");
    fireEvent.change(box, { target: { value: "x".repeat(8_001) } });
    fireEvent.keyDown(box, { key: "Enter", metaKey: true });
    fireEvent.change(box, { target: { value: "Which pan?" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(starts(mac)).toEqual([]);
    fireEvent.keyDown(box, { key: "Enter", metaKey: true });
    await waitFor(() => expect(starts(mac)).toHaveLength(1));
    expect(starts(mac)[0]).toMatchObject({ agent: "codex", pick: { justChat: true, note: "Which pan?" } });
  });
});

describe("ending one chat", () => {
  const stops = (mac: DemoMac) => mac.calls.filter(({ action }) => action === "stop").map(({ input }) => input);

  it("is offered while it waits, and leaves the one beside it alone", async () => {
    const { mac } = await openOnIpad(agent(951, "run-951-codex"), arrangeSeveralChats);
    tap(await screen.findByRole("button", { name: "Stop Codex…" }));
    const sheet = within(await screen.findByRole("dialog", { name: /^Stop Codex/ }));
    tap(sheet.getByRole("button", { name: "Stop agent" }));
    await waitFor(() => expect(stops(mac)).toEqual([{ runId: "run-951-codex" }]));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Stop Codex…" })).toBeNull());
    expect(mac.read().runs.get("t-951")).toBeDefined();
  });

  it("is offered beside an unsent reply, and clears one that failed", async () => {
    const { mac } = await openOnIpad(agent(951));
    fireEvent.change(await screen.findByRole("textbox", { name: "Message Claude" }), { target: { value: "Half" } });
    expect(button("Stop Claude…")).toBeEnabled();
    act(() => mac.setRun(951, "failed", 1));
    tap(await screen.findByRole("button", { name: "Clear failed agent…" }));
    expect(await screen.findByRole("dialog", { name: /^Clear Claude/ })).toBeVisible();
  });

  it("is not offered for one that is over, or that runs on another Mac", async () => {
    const { mac, unmount } = await openOnIpad(agent(803, "old-chat"), arrangeEarlierRuns);
    await screen.findByText(/41 of 42 lists match/);
    expect(screen.queryByRole("button", { name: /^(Stop|Clear)/ })).toBeNull();
    unmount();
    expect(mac.calls).toEqual([]);
    await openOnIpad(agent(951), (demo) => {
      const runs = new Map(demo.read().runs);
      runs.set("t-951", { ...runs.get("t-951")!, otherMac: "Studio Mac" });
      demo.change({ runs });
    });
    expect(await screen.findByText(/Runs on Studio Mac/)).toBeVisible();
    expect(screen.queryByRole("button", { name: /^(Stop|Clear)/ })).toBeNull();
  });
});

describe("several chats", () => {
  it("are tabs of their own, each with its own reply", async () => {
    await openOnIpad(agent(951, "run-951-codex"), arrangeSeveralChats);
    expect(tabNames(951)).toEqual(["Details", "Claude", "Codex?"]);
    expect(openTab(951)).toBe("Codex?");
    tap(tabs(951).getByRole("button", { name: /^Claude/ }));
    const reply = await screen.findByRole("textbox", { name: /Message Claude/ });
    fireEvent.change(reply, { target: { value: "For Claude" } });
    tap(tabs(951).getByRole("button", { name: /^Codex/ }));
    await waitFor(() => expect(screen.queryByDisplayValue("For Claude")).toBeNull());
    tap(tabs(951).getByRole("button", { name: /^Claude/ }));
    expect(await screen.findByDisplayValue("For Claude")).toBeVisible();
  });

  it("stay on the one being read when another one asks something", async () => {
    const { mac } = await openOnIpad(agent(951));
    expect(tabNames(951)).toEqual(["Details", "Chat"]);
    act(() => arrangeSeveralChats(mac));
    await waitFor(() => expect(tabNames(951)).toEqual(["Details", "Claude", "Codex?"]));
    expect(openTab(951)).toBe("Claude");
  });

  it("are one again in a narrow window", async () => {
    await openOnIpad(agent(951), arrangeSeveralChats);
    act(() => setWindowWidth(390));
    expect(screen.queryByRole("navigation", { name: "Parts of TKT-951" })).toBeNull();
    act(() => setWindowWidth(SIDEWAYS));
    await waitFor(() => expect(tabNames(951)).toHaveLength(3));
  });
});

describe("earlier chats", () => {
  it("are read, and offer a new start", async () => {
    const { mac } = await openOnIpad(803, arrangeEarlierRuns);
    tap(button(/^Read the chat with Claude/));
    expect(await screen.findByText(/41 of 42 lists match/)).toBeVisible();
    expect(openTab(803)).toBe("Chat");
    expect(button("Start again…")).toBeVisible();
    expect(mac.calls).toEqual([]);
  });

  it("in a terminal go on where they left off, with status and Stop alone", async () => {
    const { mac } = await openOnIpad(803, arrangeEarlierRuns);
    const sheet = await openPanel(() => button(/^Resume Codex/), "Resume Codex on TKT-803?");
    tap(sheet.getByRole("button", { name: "Resume" }));
    expect(sheet.queryByRole("button", { name: "Cancel" })).toBeNull();
    await waitFor(() => expect(mac.read().runs.get("t-803")).toMatchObject({ id: "old-terminal-again" }));
    await waitFor(() => expect(openTab(803)).toBe("Chat"));
    expect(screen.queryByRole("textbox", { name: /Message/ })).toBeNull();
    expect(button(/^Stop/)).toBeVisible();
  });
});
