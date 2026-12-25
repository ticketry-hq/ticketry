import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { OUTCOME_UNKNOWN } from "../data/actions/refusalMessages";
import { connectedPhone } from "../data/testing/connectedPhone";
import { MacRefusal } from "../data/testing/fakePhoneLink";
import type { DemoMac } from "../demo/demoMac";
import { button, renderDemoPhone, tap } from "../demo/renderDemoPhone";
import { PhoneLinkError } from "../link/phoneLink";

beforeEach(() => localStorage.clear());

const sheet = () => within(screen.getByRole("dialog", { name: "New conversation" }));
const inSheet = (name: string | RegExp) => sheet().getByRole("button", { name });
const message = () => screen.getByLabelText("First message");
const say = (text: string) => fireEvent.change(message(), { target: { value: text } });
const home = (moduleId: string | null) => ({ screen: "home", moduleId }) as const;
const openFromMenu = () => {
  tap(button("Add or search"));
  tap(within(screen.getByText("Search tickets").parentElement!).getByRole("button", { name: /^New conversation/ }));
};
const openHere = () => tap(within(screen.getByRole("region", { name: "Conversations" }))
  .getByRole("button", { name: "New conversation" }));
const starts = (mac: DemoMac) => mac.calls.filter(({ action }) => action === "startConversation").map(({ input }) => input);
const fails = (mac: DemoMac, over = {}) => mac.failNext("startConversation", "Your Mac did not answer.", over);

async function startAndFail(text: string): Promise<void> {
  say(text);
  tap(inSheet("Start"));
  await sheet().findByText("Your Mac did not answer.");
}

describe("starting a conversation", () => {
  it("goes to the module in view with the Mac's default agent, and opens the chat", async () => {
    const { mac } = renderDemoPhone(home("sh"));
    openFromMenu();
    expect(message()).toHaveFocus();
    expect(inSheet("Shopping")).toHaveAttribute("aria-pressed", "true");
    expect(inSheet("Default")).toHaveAttribute("aria-pressed", "true");
    expect(inSheet("Start")).toBeDisabled();
    say("   ");
    expect(inSheet("Start")).toBeDisabled();
    say("  Which shop is closest?  ");
    tap(inSheet("Start"));
    expect(inSheet("Starting…")).toBeDisabled();
    expect(await screen.findByLabelText("Message Claude")).toBeVisible();
    expect(screen.getByText("Which shop is closest?")).toBeVisible();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(starts(mac)).toEqual([
      { requestId: expect.any(String), moduleId: "sh", agent: null, text: "Which shop is closest?" },
    ]);
    // Nothing of it stays behind.
    tap(button("Back"));
    await screen.findByRole("navigation", { name: "Modules" });
    openHere();
    expect(message()).toHaveValue("");
  });

  it("takes another module and agent", async () => {
    const { mac } = renderDemoPhone(home("sh"));
    openHere();
    say("Why?");
    tap(inSheet("Photos"));
    tap(inSheet("Codex"));
    tap(inSheet("Start"));
    await screen.findByLabelText("Message Codex");
    expect(starts(mac)[0]).toMatchObject({ moduleId: "ph", agent: "codex" });
  });

  it("says why nothing can start in a module without a folder", () => {
    renderDemoPhone(home("ti"));
    openHere();
    say("Why?");
    expect(sheet().getByText(/^Timers has no folder on your Mac/)).toBeVisible();
    expect(sheet().queryByRole("group", { name: "Agent" })).toBeNull();
    expect(inSheet("Start")).toBeDisabled();
    tap(inSheet("Recipes"));
    expect(inSheet("Start")).toBeEnabled();
  });

  it("keeps the draft when it is closed, and opens it for the module it was opened from", () => {
    renderDemoPhone(home("sh"));
    openHere();
    say("Half a thought");
    tap(button("Close"));
    expect(screen.getByText("Draft kept")).toBeVisible();
    tap(button(/^Recipes 1/));
    openFromMenu();
    expect(message()).toHaveValue("Half a thought");
    expect(inSheet("Shopping")).toHaveAttribute("aria-pressed", "true");
    tap(button("Close"));
    openHere();
    expect(inSheet("Recipes")).toHaveAttribute("aria-pressed", "true");
  });

  it("says how it went when the sheet was closed meanwhile", async () => {
    renderDemoPhone(home("sh"));
    openHere();
    say("Which shop is closest?");
    tap(inSheet("Start"));
    tap(button("Close"));
    expect(await screen.findByText("Conversation started")).toBeVisible();
    expect(screen.getByRole("navigation", { name: "Modules" })).toBeVisible();
    tap(button("Open"));
    expect(await screen.findByText("Which shop is closest?")).toBeVisible();
  });
});

describe("trying again", () => {
  it("is the same request for the same words, also after closing the sheet and the app", async () => {
    const first = renderDemoPhone(home("sh"), fails);
    openHere();
    await startAndFail("Which shop is closest?");
    expect(message()).toHaveValue("Which shop is closest?");
    fails(first.mac);
    tap(inSheet("Try again"));
    await waitFor(() => expect(starts(first.mac)).toHaveLength(2));
    await sheet().findByText("Your Mac did not answer.");
    tap(button("Close"));
    first.unmount();

    const second = renderDemoPhone(home("re"));
    openFromMenu();
    tap(inSheet("Start"));
    await screen.findByLabelText("Message Claude");
    const ids = [...starts(first.mac), ...starts(second.mac)].map(({ requestId }) => requestId);
    expect(new Set(ids).size).toBe(1);
    expect(starts(second.mac)[0]).toMatchObject({ moduleId: "sh" });
  });

  it.each([
    ["the words", () => say("Which shop is open?")],
    ["the module", () => tap(inSheet("Photos"))],
    ["the agent", () => tap(inSheet("Codex"))],
  ])("is another request once %s changed", async (_what, change) => {
    const { mac } = renderDemoPhone(home("sh"), fails);
    openHere();
    await startAndFail("Which shop is closest?");
    change();
    tap(inSheet("Try again"));
    await waitFor(() => expect(starts(mac)).toHaveLength(2));
    const [first, second] = starts(mac);
    expect(second.requestId).not.toBe(first.requestId);
    await screen.findByLabelText(/^Message C/);
  });

  it("is another request after a refusal the Mac settled for good", async () => {
    const { mac } = renderDemoPhone(home("sh"), (demo) => fails(demo, { spent: true }));
    openHere();
    await startAndFail("Which shop is closest?");
    tap(inSheet("Try again"));
    await screen.findByLabelText("Message Claude");
    const [first, second] = starts(mac);
    expect(second).toEqual({ ...first, requestId: expect.any(String) });
    expect(second.requestId).not.toBe(first.requestId);
  });
});

describe("trying again after the Mac's settings changed", () => {
  const words = "Which shop is closest?";
  const turnOffCodex = (mac: DemoMac) => act(() => mac.change({ agents: ["claude"] }));

  async function loseTheAnswerFromCodex() {
    const phone = renderDemoPhone(home("sh"), fails);
    openHere();
    tap(inSheet("Codex"));
    await startAndFail(words);
    turnOffCodex(phone.mac);
    return phone;
  }

  it("asks for the same start while its agent is turned off, also after closing the app", async () => {
    const first = await loseTheAnswerFromCodex();
    expect(inSheet("Codex")).toHaveAttribute("aria-pressed", "true");
    expect(inSheet("Default")).toHaveAttribute("aria-pressed", "false");
    expect(sheet().getByText(/^Codex is turned off on your Mac now\./)).toBeVisible();
    fails(first.mac);
    tap(inSheet("Try again"));
    await waitFor(() => expect(starts(first.mac)).toHaveLength(2));
    await sheet().findByText("Your Mac did not answer.");
    first.unmount();

    const second = renderDemoPhone(home("sh"), (mac) => mac.change({ agents: ["claude"] }));
    openHere();
    tap(inSheet("Start"));
    await screen.findByLabelText("Message Codex");
    const [ask, ...again] = [...starts(first.mac), ...starts(second.mac)];
    expect(ask).toMatchObject({ agent: "codex", text: words });
    expect(again).toEqual([ask, ask]);
  });

  it("starts anew only once the person picks another agent", async () => {
    const { mac } = await loseTheAnswerFromCodex();
    tap(inSheet("Default"));
    expect(sheet().queryByRole("button", { name: "Codex" })).toBeNull();
    tap(inSheet("Try again"));
    await screen.findByLabelText("Message Claude");
    const [first, second] = starts(mac);
    expect(second).toMatchObject({ agent: null, text: words });
    expect(second.requestId).not.toBe(first.requestId);
  });

  it("falls back to the default for an agent that was only chosen", () => {
    const { mac } = renderDemoPhone(home("sh"));
    openHere();
    tap(inSheet("Codex"));
    turnOffCodex(mac);
    expect(sheet().queryByRole("button", { name: "Codex" })).toBeNull();
    expect(inSheet("Default")).toHaveAttribute("aria-pressed", "true");
  });

  it("never starts a second agent on a Mac that calls the repeat a conflict", async () => {
    const { mac: olderMac, actions, stop } = await connectedPhone();
    const launched: unknown[] = [];
    olderMac.answers.CreateAgentRun = ({ input }) => {
      const { clientRequestId } = input as { clientRequestId: string };
      if (launched.includes(clientRequestId)) throw new MacRefusal("terminal_launch_conflict");
      launched.push(clientRequestId);
      throw new PhoneLinkError("unreachable", "");
    };
    renderDemoPhone(home("sh"), (demo) => { demo.actions.startConversation = actions.startConversation; });
    openHere();
    say(words);
    tap(inSheet("Start"));
    await sheet().findByText(OUTCOME_UNKNOWN);
    for (const tries of [2, 3, 4]) {
      tap(inSheet("Try again"));
      await waitFor(() => expect(olderMac.count("CreateAgentRun")).toBe(tries));
      await sheet().findByText("This was sent before. Look for its conversation, or change the message to start another.");
    }
    expect(launched).toHaveLength(1);
    stop();
  });
});

it("is locked while the Mac is offline, and keeps what was typed", () => {
  const { mac } = renderDemoPhone(home("sh"));
  openHere();
  say("Which shop is closest?");
  act(() => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
  expect(inSheet("Start")).toBeDisabled();
  tap(button("Close"));
  expect(within(screen.getByRole("region", { name: "Conversations" }))
    .getByRole("button", { name: "New conversation" })).toBeDisabled();
  tap(button("Add or search"));
  expect(button(/New conversation needs your Mac/)).toBeDisabled();
});
