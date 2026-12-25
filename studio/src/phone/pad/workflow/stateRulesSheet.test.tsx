import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

const sheet = () => screen.findByRole("dialog", { name: "Rules for Review" });
const field = (name: string) =>
  within(screen.getByRole("dialog")).getByLabelText<HTMLTextAreaElement>(name);
const fill = (name: string, value: string) => fireEvent.change(field(name), { target: { value } });
const arrives = () => screen.getByRole("switch", { name: /^Start an agent when a/ });
const saveButton = () => button("Save rules");

async function openRules(arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone({ screen: "home", moduleId: "re" }, arrange);
  tap(await screen.findByRole("button", { name: "Rules for Review" }));
  await sheet();
  return phone;
}

it("shows one state's rules, and says before saving how many tickets they count for", async () => {
  await openRules();
  expect(arrives()).toBeChecked();
  expect(field("Prompt")).toHaveValue("Read the change against the ticket. Report what is missing, then stop.");
  expect(field("Skills, one on each line")).toHaveValue("code-review");
  expect(field("Agent and model")).toHaveDisplayValue("Your Mac’s default (Claude)");
  expect(field("Done")).toHaveDisplayValue("Only a person");
  expect(field("Implement")).toHaveDisplayValue("A person or an agent");
  expect(field("Spec")).toHaveDisplayValue("Not allowed");
  expect(screen.getByText("This counts for every Story in Review, in all modules, not for one ticket.")).toBeVisible();
  expect(saveButton()).toBeDisabled();
});

it("saves with Command-Return, closes, and gives focus back to the gear", async () => {
  await openRules();
  tap(arrives());
  fireEvent.change(field("Agent and model"), { target: { value: "claude/model/claude-opus-5-6" } });
  fireEvent.change(field("Effort"), { target: { value: "high" } });
  fill("Skills, one on each line", "code-review\n\n research, tdd\n");
  fireEvent.change(field("Done"), { target: { value: "agents" } });
  fireEvent.keyDown(field("Prompt"), { key: "Enter", metaKey: true });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByText("Rules saved for every Story in Review")).toBeVisible();
  expect(button("Rules for Review")).toHaveFocus();
  tap(button("Rules for Review"));
  await sheet();
  expect(arrives()).not.toBeChecked();
  expect(field("Agent and model")).toHaveDisplayValue("Opus 5.6");
  expect(field("Effort")).toHaveDisplayValue("High");
  expect(field("Skills, one on each line")).toHaveValue("code-review\nresearch\ntdd");
  expect(field("Done")).toHaveDisplayValue("A person or an agent");
  // The other type kept its own.
  tap(button("Task"));
  expect(arrives()).toBeChecked();
});

it("keeps what was entered when the rules changed meanwhile, and saves it on the new ones", async () => {
  await openRules((mac) => { mac.situation.workflow = "changed"; });
  fill("Prompt", "Read it twice.");
  tap(saveButton());
  expect(await screen.findByRole("alert")).toHaveTextContent(/changed meanwhile/);
  // Theirs is loaded where nothing was entered.
  expect(field("Skills, one on each line")).toHaveValue("research");
  expect(field("Prompt")).toHaveValue("Read it twice.");
  tap(saveButton());
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("keeps an unfinished change over closing, narrowing and widening", async () => {
  await openRules();
  fill("Prompt", "Half a thought");
  setWindowWidth(BESIDE);
  expect(screen.queryByRole("dialog")).toBeNull();
  setWindowWidth(SIDEWAYS);
  await sheet();
  expect(field("Prompt")).toHaveValue("Half a thought");
  fireEvent.keyDown(field("Prompt"), { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  tap(button("Rules for Review"));
  await sheet();
  expect(field("Prompt")).toHaveValue("Half a thought");
  tap(button("Undo changes"));
  expect(field("Prompt")).toHaveValue("Read the change against the ticket. Report what is missing, then stop.");
});

it("shows the rules but saves nothing while the Mac is away", async () => {
  await openRules((mac) => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
  tap(arrives());
  expect(saveButton()).toBeDisabled();
});

it("says so when no type uses the state", async () => {
  await openRules((mac) => { mac.situation.workflow = "unused"; });
  expect(within(await sheet()).getByText("No ticket type uses this state. Add it to one on your Mac.")).toBeVisible();
});
