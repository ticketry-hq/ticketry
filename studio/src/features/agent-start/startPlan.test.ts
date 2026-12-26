import { describe, expect, it } from "vitest";
import { launchPickFor, savedLaunchFor, startPlan, type StartInputs } from "./startPlan";
import type { StartMac } from "./startModel";
import { macBookAccounts, miniAccounts } from "../../test/startOptionsFixture";

const book: StartMac = { macId: "book", name: "MacBook Pro", isLocal: true, models: "known", accounts: macBookAccounts, blocked: null };
const mini: StartMac = { macId: "mini", name: "Mac mini", isLocal: false, models: "known", accounts: miniAccounts, blocked: null };
const team = { id: "claude_2", name: "Team" };
const eds = { id: "claude_eds", name: "EDS" };

const inputs = (over: Partial<StartInputs> = {}): StartInputs => ({
  draft: { note: "" }, own: undefined, saved: {},
  fallback: { provider: "claude", model: "opus", reasoning: "high" },
  macs: [book, mini], defaultHost: "t3_thread",
  stage: { issueTypeId: "story", stateId: "implement" },
  ...over,
});

describe("startPlan", () => {
  it("shows the stage's own model by name and sends no choice for it", () => {
    const plan = startPlan(inputs());
    expect(plan).toMatchObject({ mac: book, title: "Opus 5.6 · Team", effort: "high", host: "t3_thread", scope: "run", problem: null });
    expect(launchPickFor(plan, { note: "  " }, false)).toEqual({});
  });

  it("tells another Mac the model, by the account that Mac has under that name", () => {
    const plan = startPlan(inputs({ draft: { note: "", macId: "mini" } }));
    expect(plan).toMatchObject({ mac: mini, title: "Opus 5.6 · team", problem: null, chatOnly: "other-mac" });
    expect(plan.choice).toEqual({
      provider: "claude", account: { id: "claude_team", name: "team" }, model: "claude-opus-5-6", reasoning: "high",
    });
  });

  it("keeps a model the Mac lacks and says so, never choosing another", () => {
    const choice = { provider: "claude", account: eds, model: "claude-fable-5-2", reasoning: "max" };
    const plan = startPlan(inputs({ draft: { note: "", choice, macId: "mini" } }));
    expect(plan.found).toBeNull();
    expect(plan.title).toBe("Fable 5.2 · EDS");
    expect(plan.choice).toEqual(choice);
    expect(plan.problem).toMatchObject({
      kind: "model", text: "Mac mini doesn’t have Fable 5.2 · EDS",
      through: { account: { id: "antigravity" }, model: { slug: "claude-fable-5-2" } },
    });
  });

  it("says when a Mac has no account of that kind signed in", () => {
    const choice = { provider: "codex", account: { id: "codex", name: "Codex" }, model: "gpt-6.3-astra" };
    expect(startPlan(inputs({ draft: { note: "", choice, macId: "mini" } })).problem)
      .toMatchObject({ kind: "model", text: "Mac mini has no Codex account switched on", through: null });
  });

  it("never lets a switched-off account's namesake stand in for it", () => {
    const accounts = [
      { ...macBookAccounts[0]!, enabled: false },
      { ...macBookAccounts[0]!, id: "claude_other" },
    ];
    const choice = { provider: "claude", account: team, model: "claude-opus-5-6" };
    expect(startPlan(inputs({ macs: [{ ...book, accounts }], draft: { note: "", choice } })).found).toBeNull();
  });

  it("does not call a model missing from a list that is only a stand-in", () => {
    const choice = { provider: "claude", model: "claude-new" };
    expect(startPlan(inputs({ macs: [{ ...book, models: "catalogue" }], draft: { note: "", choice } })).problem).toBeNull();
  });

  it("follows what was saved, field by field, and lets this start override it", () => {
    const saved = { choice: { provider: "codex", account: { id: "codex", name: "Codex" }, model: "gpt-6.3-astra" }, macId: "mini", host: "terminal" as const };
    expect(startPlan(inputs({ saved, own: saved }))).toMatchObject({ mac: mini, host: "t3_thread", scope: "ticket" });
    expect(startPlan(inputs({ saved, own: saved, draft: { note: "", macId: "book" } })))
      .toMatchObject({ mac: book, host: "terminal", title: "GPT-6.3 Astra", problem: null });
  });

  it("blocks a saved Mac that left the Board instead of running here", () => {
    const plan = startPlan(inputs({ saved: { macId: "gone" } }));
    expect(plan.mac.isLocal).toBe(false);
    expect(plan.problem).toMatchObject({ kind: "mac", waiting: false });
  });

  it("runs Antigravity in chat even where terminal was chosen", () => {
    const choice = { provider: "agy", account: { id: "antigravity", name: "Antigravity" }, model: "claude-opus-5-5" };
    expect(startPlan(inputs({ draft: { note: "", choice, host: "terminal" } })))
      .toMatchObject({ host: "t3_thread", chatOnly: "antigravity" });
  });

  it("keeps a stage scope to the stage it was chosen for", () => {
    const draft = { note: "", scope: "stage:story:implement" };
    expect(startPlan(inputs({ draft })).scope).toBe("stage");
    expect(startPlan(inputs({ draft, stage: { issueTypeId: "story", stateId: "review" } })).scope).toBe("run");
  });

  it("saves the shown model and Mac together", () => {
    const plan = startPlan(inputs());
    expect(savedLaunchFor(plan, undefined)).toEqual({
      choice: { provider: "claude", account: team, model: "claude-opus-5-6", reasoning: "high" }, macId: "book",
    });
  });

  it("sends the note and a plain chat with the pick", () => {
    expect(launchPickFor(startPlan(inputs()), { note: " Keep it small. " }, true))
      .toEqual({ note: "Keep it small.", justChat: true });
  });
});
