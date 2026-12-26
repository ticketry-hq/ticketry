import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActionResult } from "../data/phoneData";
import { arrangeConversations } from "../demo/demoConversations";
import type { DemoMac } from "../demo/demoMac";
import { button, renderDemoPhone, tap } from "../demo/renderDemoPhone";

beforeEach(() => localStorage.clear());

const sheet = () => within(screen.getByRole("dialog"));
const REFUSAL = "Your Mac could not do this.";

const QUESTIONS = [
  {
    ask: "Stop agent…", action: "stop", yes: "Stop agent", doing: "Stopping…", no: "Keep running", hide: "Close",
    done: "Agent stopped", problem: `Plan a week of dinners: ${REFUSAL}`,
  },
  {
    ask: "Close chat…", action: "closeConversation", yes: "Stop and close", doing: "Closing…", no: "Keep it", hide: "Hide this",
    done: "Chat closed", problem: `Close “Plan a week of dinners”: ${REFUSAL}`,
  },
] as const;

describe.each(QUESTIONS)("$ask on a slow Mac", ({ ask, action, yes, doing, no, hide, done, problem }) => {
  /** The question is open, and the Mac answers only when told to. */
  function open() {
    const { mac } = renderDemoPhone({ screen: "conversation", runId: "c-plan" }, arrangeConversations);
    const request = holdAnswer(mac, action);
    const again = () => {
      tap(button("More actions"));
      tap(sheet().getByRole("button", { name: ask }));
    };
    again();
    return { ...request, again };
  }
  const press = (name: string) => tap(sheet().getByRole("button", { name }));

  it("can be cancelled until it is confirmed", () => {
    const { asked } = open();
    press(no);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(asked).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Message Claude")).toBeVisible();
  });

  it("offers no way back once confirmed, only to put the sheet away while it goes on", async () => {
    const { asked, answer } = open();
    press(yes);
    expect(sheet().getByRole("button", { name: doing })).toBeDisabled();
    expect(sheet().queryByRole("button", { name: no })).toBeNull();
    press(hide);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText(done)).toBeNull();
    await answer({ ok: true, value: undefined });
    expect(await screen.findByText(done)).toBeVisible();
    expect(asked).toHaveBeenCalledOnce();
  });

  it("can be cancelled again after the Mac refused", async () => {
    const { asked, answer } = open();
    press(yes);
    await answer({ ok: false, message: REFUSAL });
    expect(sheet().getByRole("alert")).toHaveTextContent(REFUSAL);
    expect(sheet().getByRole("button", { name: yes })).toBeEnabled();
    expect(sheet().queryByRole("button", { name: hide })).toBeNull();
    press(no);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(asked).toHaveBeenCalledOnce();
    expect(screen.getByLabelText("Message Claude")).toBeVisible();
  });

  it("tells of a refusal that comes after the sheet was put away", async () => {
    const { answer, again } = open();
    press(yes);
    press(hide);
    await answer({ ok: false, message: REFUSAL });
    expect(await screen.findByText(problem)).toBeVisible();
    again();
    expect(sheet().getByRole("button", { name: no })).toBeEnabled();
  });

  it("keeps the keyboard and VoiceOver in the sheet when the pressed button is switched off", async () => {
    const { answer } = open();
    press(yes);
    expect(screen.getByRole("dialog")).toHaveFocus();
    await answer({ ok: false, message: REFUSAL });
    expect(screen.getByRole("dialog")).toHaveFocus();
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});

function holdAnswer(mac: DemoMac, action: "stop" | "closeConversation") {
  let settle = (_: ActionResult) => {};
  const asked = vi.spyOn(mac.actions, action).mockReturnValue(new Promise((resolve) => { settle = resolve; }));
  return { asked, answer: (result: ActionResult) => act(async () => settle(result)) };
}
