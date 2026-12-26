import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { arrangeSeveralChats } from "../../demo/pad/ticketScenarios";
import { button, tap } from "../../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { openOnIpad, openPanel } from "./testing/openOnIpad";

afterEach(() => vi.unstubAllGlobals());

const agent = (runId?: string) => ({ screen: "agent", ticketId: "t-951", ...(runId && { runId }) }) as const;
const tab = (name: RegExp) =>
  within(screen.getByRole("navigation", { name: "Parts of TKT-951" })).getByRole("button", { name });
const box = () => within(document.body).getByRole<HTMLTextAreaElement>("textbox", { name: /^(Message|Type an answer)/ });
const write = (value: string) => fireEvent.change(box(), { target: { value } });

describe("an unsent reply belongs to the run it was written to", () => {
  it("and never shows in another agent's box once its own has ended", async () => {
    const { mac } = await openOnIpad(agent(), arrangeSeveralChats);
    tap(tab(/^Claude/));
    await screen.findByRole("textbox", { name: "Message Claude" });
    write("Only for Claude");
    tap(tab(/^Codex/));
    await screen.findByRole("textbox", { name: "Type an answer" });
    expect(box()).toHaveValue("");
    await act(async () => void await mac.actions.stop({ runId: "run-951" }));
    await waitFor(() => expect(tab(/^Chat/)).toBeVisible());
    expect(box()).toHaveValue("");
    // A narrow window shows the ticket's one agent, which is Codex now.
    act(() => setWindowWidth(BESIDE));
    expect(box()).toHaveValue("");
    act(() => setWindowWidth(SIDEWAYS));
    await screen.findByRole("navigation", { name: "Parts of TKT-951" });
    expect(box()).toHaveValue("");
  });

  it("and is the same one in a narrow window, whichever agent that shows", async () => {
    await openOnIpad(agent("run-951-codex"), arrangeSeveralChats);
    await screen.findByRole("textbox", { name: "Type an answer" });
    write("For Codex");
    tap(tab(/^Claude/));
    await screen.findByRole("textbox", { name: "Message Claude" });
    write("For Claude");
    act(() => setWindowWidth(BESIDE));
    expect(box()).toHaveValue("For Claude");
  });

  it("and stays there when another chat starts beside it, which gets its own", async () => {
    const { mac } = await openOnIpad(agent());
    write("For the one that works");
    tap(tab(/^Details/));
    const sheet = await openPanel(() => button("Start another chat…"), "Start TKT-951");
    // Long enough to write to it before there is a run.
    Object.assign(mac.pace, { answer: 60 });
    tap(sheet.getByRole("button", { name: "Codex" }));
    tap(sheet.getByRole("button", { name: "Start Codex" }));
    await screen.findByRole("textbox", { name: "Message Codex" });
    expect(box()).toHaveValue("");
    write("For the new one");
    await waitFor(() => expect(tab(/^Codex/)).toHaveAttribute("aria-current", "true"));
    await waitFor(() => expect(mac.runsOf("t-951")).toHaveLength(2));
    expect(box()).toHaveValue("For the new one");
    tap(tab(/^Claude/));
    await waitFor(() => expect(box()).toHaveValue("For the one that works"));
  });

  it("and goes along when the start is tried again under a new request", async () => {
    const { mac } = await openOnIpad(agent());
    mac.failNext("start", "Your Mac was busy.", { spent: true });
    tap(tab(/^Details/));
    const sheet = await openPanel(() => button("Start another chat…"), "Start TKT-951");
    Object.assign(mac.pace, { answer: 60 });
    tap(sheet.getByRole("button", { name: "Codex" }));
    tap(sheet.getByRole("button", { name: "Start Codex" }));
    await screen.findByRole("textbox", { name: "Message Codex" });
    write("Mind the freezer");
    await screen.findByText("TKT-951: Your Mac was busy.");
    expect(screen.queryByDisplayValue("Mind the freezer")).toBeNull();
    tap(button("Retry"));
    await screen.findByRole("textbox", { name: "Message Codex" });
    expect(box()).toHaveValue("Mind the freezer");
    await waitFor(() => expect(mac.runsOf("t-951")).toHaveLength(2));
    await waitFor(() => expect(tab(/^Codex/)).toHaveAttribute("aria-current", "true"));
    expect(box()).toHaveValue("Mind the freezer");
  });

  it("and goes on with the next agent when the person starts one after it ended", async () => {
    const { mac } = await openOnIpad(agent());
    write("Still to say");
    await act(async () => void await mac.actions.stop({ runId: "run-951" }));
    const sheet = await openPanel(() => button("Start again…"), "Start TKT-951");
    tap(sheet.getByRole("button", { name: /^Start Claude/ }));
    await screen.findByRole("textbox", { name: "Message Claude" });
    expect(box()).toHaveValue("Still to say");
    await waitFor(() => expect(mac.runsOf("t-951")).toHaveLength(1));
    expect(box()).toHaveValue("Still to say");
  });
});
