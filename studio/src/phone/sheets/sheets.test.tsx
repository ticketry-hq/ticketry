import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { button, renderDemoPhone, tap } from "../demo/renderDemoPhone";

const sheet = () => within(screen.getByRole("dialog"));
const ticket = (number: number) => ({ screen: "ticket", ticketId: `t-${number}` }) as const;

describe("starting", () => {
  it("asks before anything starts, and shows Starting at once", async () => {
    const { mac } = renderDemoPhone({ screen: "home", moduleId: "sh" });
    tap(button(/^Sort the list by shop aisle/));
    tap(await screen.findByRole("button", { name: /^Read the aisle/ }));
    tap(await screen.findByRole("button", { name: "Start…" }));
    expect(mac.calls).toEqual([]);
    expect(sheet().getByText("Stays in Implement")).toBeVisible();
    tap(sheet().getByRole("button", { name: "Codex" }));
    tap(sheet().getByRole("button", { name: "Start Codex" }));
    expect(button("Open agent")).toBeVisible();
    expect(screen.getByText("Starting TKT-803")).toBeVisible();
    expect(mac.calls).toEqual([
      { action: "start", input: { requestId: expect.any(String), ticketId: "t-803", agent: "codex" } },
    ]);
    await waitFor(() => expect(mac.read().runs.get("t-803")?.label).toBe("working"));
  });

  it("starts the model saved for the ticket, unless another agent is picked", async () => {
    const { mac } = renderDemoPhone(ticket(915));
    tap(button("Start…"));
    expect(sheet().getByRole("button", { name: /^Opus 5.6/ })).toHaveAttribute("aria-pressed", "true");
    expect(sheet().getByRole("button", { name: "Claude" })).toHaveAttribute("aria-pressed", "false");
    tap(sheet().getByRole("button", { name: "Codex" }));
    expect(sheet().getByRole("button", { name: "Start Codex" })).toBeVisible();
    tap(sheet().getByRole("button", { name: /^Opus 5.6/ }));
    tap(sheet().getByRole("button", { name: "Start Opus 5.6" }));
    await waitFor(() => expect(mac.read().runs.has("t-915")).toBe(true));
    expect(mac.calls).toEqual([
      { action: "start", input: { requestId: expect.any(String), ticketId: "t-915", agent: null } },
    ]);
  });

  it("offers to explore an idea or build it now", async () => {
    const { mac } = renderDemoPhone(ticket(716));
    tap(button("Start…"));
    expect(sheet().getByRole("button", { name: /Explore the idea/ })).toHaveAttribute("aria-pressed", "true");
    tap(sheet().getByRole("button", { name: /Build it now.*Moves to Implement/ }));
    expect(sheet().getByText("Uses the agent set for Implement")).toBeVisible();
    expect(sheet().queryByRole("button", { name: "Codex" })).toBeNull();
    tap(sheet().getByRole("button", { name: "Move and start" }));
    expect(await screen.findByRole("button", { name: "Move from Implement" })).toBeVisible();
    expect(mac.calls[0].action).toBe("buildNow");
  });

  it("runs sub-tickets one at a time, or only the ticket itself", async () => {
    const { mac } = renderDemoPhone(ticket(801));
    tap(button("Start…"));
    expect(sheet().getByRole("button", { name: /Run 3 one at a time/ })).toHaveAttribute("aria-pressed", "true");
    tap(sheet().getByRole("button", { name: /Only this ticket/ }));
    expect(sheet().getByRole("button", { name: "Start Claude" })).toBeVisible();
    tap(sheet().getByRole("button", { name: /Run 3 one at a time/ }));
    tap(sheet().getByRole("button", { name: "Start 1 agent" }));
    await waitFor(() => expect(mac.read().runs.has("t-803")).toBe(true));
    expect(mac.calls).toEqual([{ action: "startGroup", input: { ticketId: "t-801" } }]);
  });

  it("warns about a ticket that should finish first, and still starts", () => {
    renderDemoPhone(ticket(805));
    tap(button("Start…"));
    expect(sheet().getByText("TKT-804 should finish first. You can still start this.")).toBeVisible();
    expect(sheet().getByRole("button", { name: "Start Claude" })).toBeEnabled();
  });

  it("has only Close when the module has no folder", () => {
    renderDemoPhone(ticket(640));
    tap(button("Start…"));
    expect(sheet().getByText(/Timers has no folder on your Mac/)).toBeVisible();
    expect(sheet().getAllByRole("button").map((one) => one.textContent)).toEqual(["Close"]);
  });

  it("keeps a failure on screen, and Retry asks with the same id", async () => {
    const { mac } = renderDemoPhone(ticket(803), (demo) =>
      demo.failNext("start", "Chat is not running on your Mac."),
    );
    tap(button("Start…"));
    tap(sheet().getByRole("button", { name: "Start Claude" }));
    expect(await screen.findByText("TKT-803: Chat is not running on your Mac.")).toBeVisible();
    expect(button("Start…")).toBeVisible();
    tap(button("Retry"));
    await waitFor(() => expect(mac.read().runs.has("t-803")).toBe(true));
    const ids = mac.calls.map((call) => call.input.requestId);
    expect(ids).toEqual([ids[0], ids[0]]);
  });

  it("asks under a new id once the Mac has settled the first one", async () => {
    const { mac } = renderDemoPhone(ticket(803), (demo) =>
      demo.failNext("start", "The agent did not start on your Mac.", { spent: true }),
    );
    tap(button("Start…"));
    tap(sheet().getByRole("button", { name: "Codex" }));
    tap(sheet().getByRole("button", { name: "Start Codex" }));
    tap(await screen.findByRole("button", { name: "Retry" }));
    await waitFor(() => expect(mac.read().runs.has("t-803")).toBe(true));
    const [first, second] = mac.calls.map((call) => call.input);
    expect(second).toEqual({ ...first, requestId: expect.any(String) });
    expect(second.requestId).not.toBe(first.requestId);
  });

  it("starts the state's own agent when Build it now moved the ticket and then failed", async () => {
    const { mac } = renderDemoPhone(ticket(716), (demo) =>
      demo.failNext("buildNow", "It moved to Implement.", { spent: true, moved: true }),
    );
    tap(button("Start…"));
    tap(sheet().getByRole("button", { name: /Build it now/ }));
    tap(sheet().getByRole("button", { name: "Move and start" }));
    tap(await screen.findByRole("button", { name: "Retry" }));
    await waitFor(() => expect(mac.read().runs.has("t-716")).toBe(true));
    const [build, start] = mac.calls;
    expect(start).toEqual({
      action: "start", input: { requestId: expect.any(String), ticketId: "t-716", agent: null },
    });
    expect(start.input.requestId).not.toBe(build.input.requestId);
  });
});

describe("moving", () => {
  it("says what a move starts and why one is not possible", () => {
    renderDemoPhone(ticket(716));
    tap(button("Move from Ideas"));
    expect(sheet().getByRole("button", { name: /Ideas.*Now/ })).toHaveAttribute("aria-current", "true");
    expect(sheet().getByRole("button", { name: /Implement.*Starts an agent/ })).toBeEnabled();
    const blocked = sheet().getByRole("button", { name: /Review/ });
    expect(blocked).toBeDisabled();
    expect(blocked).toHaveTextContent("Its workflow has no step from Ideas to Review.");
    expect(blocked).not.toHaveTextContent("Starts an agent");
  });

  it("moves, then offers the agent it started", async () => {
    renderDemoPhone(ticket(716));
    tap(button("Move from Ideas"));
    tap(sheet().getByRole("button", { name: /Implement/ }));
    expect(await screen.findByText("Moved. Starting agent")).toBeVisible();
    expect(screen.queryByRole("dialog")).toBeNull();
    tap(button("Open"));
    expect(await screen.findByLabelText("Message Claude")).toBeVisible();
  });

  it("leaves the agent on a ticket at work when the next step is its own", async () => {
    const { mac } = renderDemoPhone(ticket(951));
    tap(button("Move from Implement"));
    tap(sheet().getByRole("button", { name: /Review.*Continues this agent/ }));
    expect(await screen.findByText("Moved. Claude takes the next step")).toBeVisible();
    expect(mac.read().runs.get("t-951")).toMatchObject({ id: "run-951", label: "working" });
    tap(button("Open agent"));
    expect(await screen.findByRole("button", { name: "Stop agent" })).toBeVisible();
    expect(screen.queryByText("Opening a session on your Mac…")).toBeNull();
  });

  it("says when a move takes the place of the agent that is on it", async () => {
    const { mac } = renderDemoPhone(ticket(806));
    tap(button("Move from Review"));
    tap(sheet().getByRole("button", { name: /Implement.*Replaces this agent/ }));
    expect(await screen.findByText("Moved. Starting agent")).toBeVisible();
    expect(mac.read().runs.get("t-806")?.id).not.toBe("run-806");
  });

  it("shows the agent starting until its run is there", async () => {
    const { mac } = renderDemoPhone(ticket(716));
    // The Mac moved it, and takes its time to start the agent.
    vi.spyOn(mac.actions, "move").mockResolvedValue({ ok: true, value: { arrival: { agent: "codex", how: "new", otherMac: null } } });
    tap(button("Move from Ideas"));
    tap(sheet().getByRole("button", { name: /Implement/ }));
    expect(await screen.findByText("Moved. Starting agent")).toBeVisible();
    tap(button("Open"));
    expect(await screen.findByText("Opening a session on your Mac…")).toBeVisible();
    act(() => void mac.setRun(716, "question", 0, { agent: "codex" }));
    await waitFor(() => expect(screen.queryByText("Opening a session on your Mac…")).toBeNull());
  });

  it("lets no second agent start while the move is starting one", async () => {
    const { mac } = renderDemoPhone(ticket(716));
    let moved = (_: Awaited<ReturnType<typeof mac.actions.move>>) => {};
    vi.spyOn(mac.actions, "move").mockReturnValue(new Promise((resolve) => { moved = resolve; }));
    tap(button("Move from Ideas"));
    tap(sheet().getByRole("button", { name: /Implement/ }));
    tap(button("Close"));
    tap(button("Start…"));
    expect(sheet().getByRole("button", { name: "Start Claude" })).toBeEnabled();
    act(() => moved({ ok: true, value: { arrival: { agent: "claude", how: "new", otherMac: null } } }));
    expect(await sheet().findByText("An agent is starting on this ticket.")).toBeVisible();
    expect(sheet().queryByRole("button", { name: "Start Claude" })).toBeNull();
  });

  it("says that a move to Done stops the agent", async () => {
    const { mac } = renderDemoPhone(ticket(806));
    tap(button("Move from Review"));
    tap(sheet().getByRole("button", { name: /Done.*Stops this agent/ }));
    expect(await screen.findByText("Moved to Done. Claude is stopped")).toBeVisible();
    expect(mac.read().runs.has("t-806")).toBe(false);
  });

  it("tells of a refusal that comes after the sheet was closed", async () => {
    const { mac } = renderDemoPhone(ticket(716), (demo) =>
      demo.failNext("move", "The workflow does not allow this move."),
    );
    tap(button("Move from Ideas"));
    tap(sheet().getByRole("button", { name: /Spec/ }));
    tap(button("Close"));
    expect(await screen.findByText("TKT-716: The workflow does not allow this move.")).toBeVisible();
    expect(mac.calls).toHaveLength(1);
  });

  it("stays open with the reason when the Mac refuses", async () => {
    renderDemoPhone(ticket(716), (demo) => demo.failNext("move", "The workflow does not allow this move."));
    tap(button("Move from Ideas"));
    tap(sheet().getByRole("button", { name: /Spec/ }));
    expect(await sheet().findByText("The workflow does not allow this move.")).toBeVisible();
    expect(sheet().getByRole("button", { name: /Spec/ })).toBeEnabled();
  });
});

describe("a new idea", () => {
  const openIdea = () => {
    tap(button("Add or search"));
    tap(button("New idea"));
  };

  it("keeps the draft when closed by accident, and after a reload", () => {
    const first = renderDemoPhone({ screen: "home", moduleId: "sh" });
    openIdea();
    expect(sheet().getByLabelText("Idea")).toHaveFocus();
    expect(sheet().getByRole("button", { name: "Shopping" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(sheet().getByLabelText("Idea"), { target: { value: "Show the build number" } });
    tap(screen.getByRole("button", { name: "Close" }));
    expect(screen.getByText("Draft kept")).toBeVisible();
    expect(button("Add or search")).toHaveFocus();
    first.unmount();

    renderDemoPhone();
    openIdea();
    expect(sheet().getByLabelText("Idea")).toHaveValue("Show the build number");
  });

  it("saves to its module and opens it, on a second try too", async () => {
    const { mac } = renderDemoPhone(undefined, (demo) => demo.failNext("captureIdea", "Your Mac did not answer."));
    openIdea();
    fireEvent.change(sheet().getByLabelText("Idea"), { target: { value: "First words" } });
    tap(sheet().getByRole("button", { name: "Photos" }));
    tap(sheet().getByRole("button", { name: "Save to Ideas" }));
    expect(sheet().getByLabelText("Idea")).toHaveAttribute("readonly");
    expect(await sheet().findByText("Your Mac did not answer.")).toBeVisible();
    fireEvent.change(sheet().getByLabelText("Idea"), { target: { value: "Better words" } });
    tap(sheet().getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Saved to Photos")).toBeVisible();
    expect(await screen.findByRole("button", { name: /^Better words/ })).toBeVisible();
    expect(mac.calls).toHaveLength(2);
  });

  it("keeps what was written in the sheet opened again while the first save was under way", async () => {
    const { mac } = renderDemoPhone();
    let saved = (_: Awaited<ReturnType<typeof mac.actions.captureIdea>>) => {};
    vi.spyOn(mac.actions, "captureIdea").mockReturnValue(new Promise((resolve) => { saved = resolve; }));
    openIdea();
    fireEvent.change(sheet().getByLabelText("Idea"), { target: { value: "Short" } });
    tap(sheet().getByRole("button", { name: "Save to Ideas" }));
    tap(button("Close"));
    openIdea();
    fireEvent.change(sheet().getByLabelText("Details"), { target: { value: "And more" } });
    act(() => saved({ ok: true, value: { ticketId: "t-1" } }));
    expect(await screen.findByText(/^Saved to/)).toBeVisible();
    expect(sheet().getByLabelText("Details")).toHaveValue("And more");
  });
});
