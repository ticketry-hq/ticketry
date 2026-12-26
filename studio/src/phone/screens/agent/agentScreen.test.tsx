import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { DEMO_CHATS, entries } from "../../demo/demoChats";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";

const open = (number: number, arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "agent", ticketId: `t-${number}` }, arrange);

const type = (label: string, text: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value: text } });

const sent = (mac: DemoMac) => mac.calls.map((call) => call.input);

describe("replying", () => {
  it("keeps the starting prompt folded, and shows what each answer was to", () => {
    open(951, (mac) => mac.setChat(mac.setRun(951, "working", 1), {
      sequence: 1, working: true, truncated: false, request: null,
      entries: [
        ...entries("said", [["person", "The whole brief"], ["person", "Blue", "Which colour?"]]),
        { ...entries("next", [["person", "Then the tests"]])[0], status: "running" },
      ],
    }));
    expect(screen.queryByText("The whole brief")).toBeNull();
    tap(button("Show starting prompt"));
    expect(screen.getByText("The whole brief")).toBeVisible();
    expect(screen.getByText("Which colour?")).toBeVisible();
    expect(screen.getByText("Then the tests").parentElement)
      .toHaveTextContent("Waits until this step is done");
  });

  it("shows the reply at once, then as part of the chat", async () => {
    const { mac } = open(951);
    expect(button("Stop agent")).toBeVisible();
    type("Message Claude", "  Also cover the sidebar  ");
    expect(screen.queryByRole("button", { name: "Stop agent" })).toBeNull();
    tap(button("Send"));
    expect(screen.getByLabelText("Message Claude")).toHaveValue("");
    expect(screen.getByText("Also cover the sidebar")).toHaveTextContent(/Sending…$/);
    await waitFor(() => expect(screen.getByText("Also cover the sidebar")).not.toHaveTextContent(/Sending|Sent/));
    expect(screen.getAllByText("Also cover the sidebar")).toHaveLength(1);
    expect(sent(mac)).toEqual([
      { requestId: expect.any(String), runId: "run-951", text: "Also cover the sidebar" },
    ]);
  });

  it("keeps a failed reply, and Retry sends the same text under the same id", async () => {
    const { mac } = open(951, (demo) => demo.failNext("reply", "Your Mac did not answer."));
    type("Message Claude", "Use the shared hook");
    tap(button("Send"));
    expect(await screen.findByText("Your Mac did not answer.")).toBeVisible();
    expect(screen.getByText("Use the shared hook")).toBeVisible();
    tap(button("Retry"));
    await waitFor(() => expect(screen.queryByText("Your Mac did not answer.")).toBeNull());
    const [first, second] = sent(mac);
    expect(second).toEqual(first);
    await waitFor(() => expect(screen.getAllByText("Use the shared hook")).toHaveLength(1));
  });

  it("sends a turned-down reply again under a new id", async () => {
    const { mac } = open(951, (demo) =>
      demo.failNext("reply", "The agent did not take this message.", { spent: true }));
    type("Message Claude", "Use the shared hook");
    tap(button("Send"));
    await screen.findByText("The agent did not take this message.");
    tap(button("Retry"));
    await waitFor(() => expect(sent(mac)).toHaveLength(2));
    const [first, second] = sent(mac);
    expect(second.text).toBe(first.text);
    expect(second.requestId).not.toBe(first.requestId);
    await waitFor(() => expect(screen.getAllByText("Use the shared hook")).toHaveLength(1));
  });

  it("still has the failed reply after a reload", async () => {
    const first = open(951, (demo) => demo.failNext("reply", "Your Mac did not answer."));
    type("Message Claude", "Use the shared hook");
    tap(button("Send"));
    await screen.findByText("Your Mac did not answer.");
    const [{ requestId }] = sent(first.mac);
    first.unmount();

    const { mac } = open(951);
    tap(button("Retry"));
    await waitFor(() => expect(sent(mac)).toHaveLength(1));
    expect(sent(mac)[0]).toMatchObject({ requestId, text: "Use the shared hook" });
  });

  it("puts a failed reply back in the box to change it", async () => {
    const { mac } = open(951, (demo) => demo.failNext("reply", "This is too long to send."));
    type("Message Claude", "Long");
    tap(button("Send"));
    await screen.findByText("This is too long to send.");
    tap(button("Edit"));
    expect(screen.getByLabelText("Message Claude")).toHaveValue("Long");
    expect(screen.queryByText("This is too long to send.")).toBeNull();
    type("Message Claude", "Short");
    tap(button("Send"));
    await waitFor(() => expect(sent(mac)).toHaveLength(2));
    expect(sent(mac)[1].requestId).not.toBe(sent(mac)[0].requestId);
    await screen.findByText("Short");
  });

  it("keeps an unsent reply with its ticket", async () => {
    open(951);
    type("Message Claude", "Half a thought");
    tap(button("Back"));
    tap(await screen.findByRole("button", { name: /^Compare two ways/ }));
    expect(await screen.findByLabelText("Message Claude")).toHaveValue("");
    tap(button("Back"));
    tap(await screen.findByRole("button", { name: /^Share the steps/ }));
    expect(await screen.findByLabelText("Message Claude")).toHaveValue("Half a thought");
  });
});

describe("a question", () => {
  it("answers with one tap, by the question's own id, and offers the next one waiting", async () => {
    const { mac } = open(949);
    expect(screen.queryByRole("button", { name: "Stop agent" })).toBeNull();
    tap(button(/^An empty message/));
    await waitFor(() => expect(button("Next: TKT-720")).toBeVisible());
    expect(sent(mac)).toEqual([
      {
        requestId: expect.any(String),
        runId: "run-949",
        personRequestId: "req-question",
        answer: { answers: { "q-empty": "An empty message" } },
      },
    ]);
    tap(button("Next: TKT-720"));
    expect(await screen.findByRole("button", { name: "Allow once" })).toBeVisible();
    tap(button("Back"));
    expect(await screen.findByRole("navigation", { name: "Modules" })).toBeVisible();
  });

  it("takes typed words as the answer", async () => {
    const { mac } = open(949);
    type("Type an answer", "Show a hint");
    tap(button("Send"));
    await waitFor(() =>
      expect(sent(mac)[0]).toMatchObject({ answer: { answers: { "q-empty": "Show a hint" } } }),
    );
    expect(mac.calls[0].action).toBe("answer");
    await screen.findByRole("button", { name: "Stop agent" });
  });

  it("takes what is typed after an answer as a message", async () => {
    const { mac } = open(949);
    // The answer arrived, and the chat has yet to show it.
    vi.spyOn(mac.actions, "answer").mockResolvedValue({ ok: true, value: undefined });
    tap(button(/^An empty message/));
    await screen.findByLabelText("Message Claude");
    type("Message Claude", "Also the footer");
    tap(button("Send"));
    await waitFor(() => expect(sent(mac)).toHaveLength(1));
    expect(mac.calls[0]).toMatchObject({ action: "reply", input: { text: "Also the footer" } });
  });

  it("goes through several one at a time and sends them together", async () => {
    const { mac } = open(949, (demo) => demo.setChat("run-949", DEMO_CHATS.questions()));
    expect(screen.getByText("1 of 3")).toBeVisible();
    tap(button(/^Nothing: hide the button/));
    expect(screen.getByText("2 of 3")).toBeVisible();
    tap(button("Previous"));
    expect(button(/^Nothing: hide the button/)).toHaveAttribute("aria-pressed", "true");
    tap(button(/^An empty message/));
    type("Type an answer", "Oldest first");
    tap(button("Send"));
    expect(screen.getByText("3 of 3")).toBeVisible();
    expect(button("Send answer")).toBeDisabled();
    tap(button(/^Restore/));
    tap(button(/^Search/));
    tap(button(/^Keyboard/));
    tap(button(/^Keyboard/));
    expect(sent(mac)).toEqual([]);
    tap(button("Send answer"));
    await waitFor(() => expect(sent(mac)).toHaveLength(1));
    expect(sent(mac)[0]).toMatchObject({
      personRequestId: "req-questions",
      answer: {
        answers: {
          "q-empty": "An empty message",
          "q-order": "Oldest first",
          "q-tests": "Search, Restore",
        },
      },
    });
    await screen.findByRole("button", { name: "Stop agent" });
  });

  it("keeps the person's own words on their question", async () => {
    const { mac } = open(949, (demo) => demo.setChat("run-949", DEMO_CHATS.questions()));
    type("Type an answer", "A picture");
    expect(screen.getByText("This will answer the question.")).toBeVisible();
    tap(button("Send"));
    expect(screen.getByText("2 of 3")).toBeVisible();
    tap(button("Previous"));
    const words = button(/^A picture.*Your words/);
    expect(words).toHaveAttribute("aria-pressed", "true");
    tap(words);
    type("Type an answer", "Oldest first");
    tap(button("Send"));
    tap(button(/^Search/));
    type("Type an answer", "The menu");
    mac.failNext("answer", "Your Mac did not answer.");
    tap(button("Send"));
    await screen.findByText("Your Mac did not answer.");
    expect(button(/^The menu.*Your words/)).toBeVisible();
    tap(button("Retry"));
    await waitFor(() => expect(sent(mac)).toHaveLength(2));
    expect(sent(mac)[1]).toEqual(sent(mac)[0]);
    expect(sent(mac)[0]).toMatchObject({
      answer: { answers: { "q-empty": "A picture", "q-order": "Oldest first", "q-tests": "Search, The menu" } },
    });
  });

  it("does not offer to send a failed answer again once it was changed", async () => {
    const { mac } = open(949, (demo) => demo.setChat("run-949", DEMO_CHATS.questions()));
    tap(button(/^Nothing: hide the button/));
    type("Type an answer", "Oldest first");
    tap(button("Send"));
    tap(button(/^Search/));
    mac.failNext("answer", "Your Mac did not answer.");
    tap(button("Send answer"));
    await screen.findByText("Your Mac did not answer.");
    tap(button(/^Restore/));
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
    tap(button("Send answer"));
    await waitFor(() => expect(sent(mac)).toHaveLength(2));
    expect(sent(mac)[1]).toMatchObject({ answer: { answers: { "q-tests": "Search, Restore" } } });
  });

  it("cannot be answered here once the agent stopped listening", () => {
    open(949, (demo) => demo.setChat("run-949", DEMO_CHATS.closed()));
    expect(screen.getByText(/Open it in Ticketry on your Mac to answer/)).toBeVisible();
    expect(screen.queryByRole("button", { name: /An empty message/ })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});

describe("a permission request", () => {
  it("shows what the agent wants and names the request it answers", async () => {
    const { mac } = open(720);
    expect(screen.getByText(/open \.\/dist\/Ticketry\.app/)).toBeVisible();
    expect(screen.queryByRole("textbox")).toBeNull();
    tap(button("Allow for this chat"));
    expect(button("Sending…")).toBeDisabled();
    expect(button("Deny")).toBeDisabled();
    await screen.findByRole("button", { name: "Stop agent" });
    expect(sent(mac)).toEqual([
      {
        requestId: expect.any(String),
        runId: "run-720",
        personRequestId: "req-permission",
        answer: { decision: "acceptForSession" },
      },
    ]);
  });

  it("keeps the id on Retry, and takes a new one for another decision", async () => {
    const { mac } = open(720, (demo) => demo.failNext("answer", "Your Mac did not answer."));
    tap(button("Allow once"));
    await screen.findByText("Your Mac did not answer.");
    mac.failNext("answer", "Your Mac did not answer.");
    tap(button("Retry"));
    await waitFor(() => expect(sent(mac)).toHaveLength(2));
    await screen.findByText("Your Mac did not answer.");
    tap(button("Deny"));
    await screen.findByRole("button", { name: "Stop agent" });
    const [first, retry, other] = sent(mac);
    expect(retry).toEqual(first);
    expect(other).toMatchObject({ answer: { decision: "decline" } });
    expect(other.requestId).not.toBe(first.requestId);
  });
});

describe("the end of a run", () => {
  it("asks before stopping, keeps what was written, and offers to start again", async () => {
    const { mac } = open(951);
    tap(button("Stop agent"));
    expect(mac.calls).toEqual([]);
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByText("Stop Claude on TKT-951?")).toBeVisible();
    tap(dialog.getByRole("button", { name: "Stop agent" }));
    expect(await screen.findByText(/^Stopped by you/)).toBeVisible();
    expect(sent(mac)).toEqual([{ runId: "run-951" }]);
    expect(screen.getByText(/Ran bun run test tabs/)).toBeVisible();
    tap(button("Start again…"));
    tap(button("Start Claude"));
    await waitFor(() => expect(screen.getByLabelText("Message Claude")).toBeVisible());
    expect(screen.queryByText(/Stopped by you/)).toBeNull();
    await screen.findByText("Working…");
  });

  it("says when it ended somewhere else", () => {
    const { mac } = open(951);
    act(() => mac.change({ runs: new Map() }));
    expect(screen.getByText(/^This agent has ended/)).toBeVisible();
    expect(screen.getByText(/Ran bun run test tabs/)).toBeVisible();
  });

  it("shows why one failed", () => {
    open(721);
    expect(screen.getByText(/Sign in to Codex on your Mac/)).toBeVisible();
    expect(button("Start again…")).toBeEnabled();
  });

  it("clears a failed one off the board", async () => {
    const { mac } = open(721);
    tap(button("More actions"));
    tap(button("Clear failed agent…"));
    expect(screen.getByText("Clear Codex on TKT-721?")).toBeVisible();
    tap(button("Clear"));
    expect(await screen.findByText("Agent cleared")).toBeVisible();
    expect(sent(mac)).toEqual([{ runId: "run-721" }]);
  });
});

describe("runs that cannot be steered from here", () => {
  it("only shows the status of one on another Mac", () => {
    open(915, (mac) => mac.setRun(915, "question", 5, { otherMac: "MacBook Pro" }));
    expect(screen.getByText("Runs on MacBook Pro. Open it there.")).toBeVisible();
    expect(screen.getByText("Question")).toBeVisible();
    expect(screen.queryByRole("button", { name: /Stop|More|Start|Send/ })).toBeNull();
  });

  it("can stop one in a terminal, not read it", () => {
    open(804, (mac) => mac.setRun(804, "working", 5, { chat: false }));
    expect(screen.getByText(/Open it in Ticketry on your Mac to read or reply/)).toBeVisible();
    expect(screen.queryByRole("textbox")).toBeNull();
    tap(button("Stop agent…"));
    expect(screen.getByText("Stop Claude on TKT-804?")).toBeVisible();
  });
});

describe("following output", () => {
  /** jsdom has no layout; give the chat a height that grows with its entries. */
  function layOut(main: HTMLElement) {
    Object.defineProperty(main, "clientHeight", { value: 400, configurable: true });
    Object.defineProperty(main, "scrollHeight", {
      get: () => 1000 + main.querySelectorAll(".entry").length * 50,
      configurable: true,
    });
  }
  const says = (mac: DemoMac, text: string) =>
    act(() => mac.append("run-951", entries(text, [["agent", text]])));

  it("follows at the end, and leaves a reader who scrolled up where they are", () => {
    const { mac } = open(951);
    const main = screen.getByRole("main");
    layOut(main);
    says(mac, "One");
    expect(main.scrollTop).toBe(main.scrollHeight - 400);
    expect(screen.queryByRole("button", { name: "New output" })).toBeNull();

    main.scrollTop = 200;
    fireEvent.scroll(main);
    says(mac, "Two");
    expect(main.scrollTop).toBe(200);
    tap(button("New output"));
    expect(main.scrollTop).toBe(main.scrollHeight - 400);
    expect(screen.queryByRole("button", { name: "New output" })).toBeNull();
  });
});
