import { describe, expect, it } from "vitest";

import {
  ATTIC, binding, BUG, CANCELLED, DONE, IDEAS, IMPLEMENT, PHONE, rawId, READY, REVIEW,
  sampleId, sampleLinks, sampleProjectOpen, sampleTicket, SITE, STORY,
  type SampleProjectChange,
} from "../testing/sampleProject";
import type { PhoneTicketFieldsFragment } from "../generated/phoneTickets.documents";
import {
  NO_LAUNCH_CHOICES, type LaunchChoices, type SavedLaunch,
} from "../../../features/settings/launch-choices/launchChoices";
import { onlyRun, type PhoneRun } from "../phoneData";
import { moveOptions } from "./moveOptions";
import { boardWithoutRuns, boardWithRuns } from "./phoneBoard";
import { phoneCatalog } from "./phoneCatalog";
import { startOptions } from "./startOptions";

const ticketId = (number: number) => sampleId("ticket", number);

function sampleBoard(
  rows: PhoneTicketFieldsFragment[],
  options: SampleProjectChange & { runs?: Partial<PhoneRun>[] } = {},
) {
  const catalog = phoneCatalog(sampleProjectOpen(options), sampleLinks())!;
  const runs = new Map((options.runs ?? []).map((run) => [run.ticketId!, {
    ...onlyRun({
      id: "run", ticketId: run.ticketId!, agent: "claude", label: "working", since: "",
      otherMac: null, chat: true, ...run,
    }),
    ...run,
  }]));
  return { catalog, board: boardWithRuns(boardWithoutRuns(rows, catalog), runs) };
}

describe("the board", () => {
  it("lists modules in the person's order and leaves hidden ones out", () => {
    const { board } = sampleBoard([sampleTicket(1, { module: ATTIC })]);
    expect(board.modules.map(({ name, folderLinked }) => [name, folderLinked])).toEqual([
      ["Site", false], ["Phone", true],
    ]);
    // Now and Search still name the hidden module of a ticket.
    expect(board.moduleById.get(board.tickets[0]!.moduleId!)?.name).toBe("Attic");
  });

  it("orders tickets by rank, byte by byte, and names them by project", () => {
    const { board } = sampleBoard([
      sampleTicket(1, { rank: "b" }), sampleTicket(2, { rank: "V" }), sampleTicket(3, { rank: "a" }),
    ]);
    expect(board.tickets.map(({ key }) => key)).toEqual(["SMP-2", "SMP-3", "SMP-1"]);
  });

  it("nests sub-tickets, and counts a module as nobody's parent", () => {
    const { board } = sampleBoard([
      sampleTicket(1), sampleTicket(3, { parent: 1, rank: "b" }), sampleTicket(2, { parent: 1, rank: "a" }),
    ]);
    expect(board.ticketById.get(ticketId(1))?.parentId).toBeNull();
    expect(board.childrenOf.get(ticketId(1))?.map(({ key }) => key)).toEqual(["SMP-2", "SMP-3"]);
  });

  it("drops a ticket archived since the list was read, and its run", () => {
    const { board } = sampleBoard([sampleTicket(1, { archived: true })], {
      runs: [{ ticketId: ticketId(1) }],
    });
    expect(board.tickets).toEqual([]);
    expect(board.runByTicket.size).toBe(0);
  });
});

describe("moving", () => {
  const moves = (state: number, options: Parameters<typeof sampleBoard>[1] = {}, module = PHONE) => {
    const { board, catalog } = sampleBoard([sampleTicket(1, { state, module })], options);
    return moveOptions(board, catalog, ticketId(1));
  };

  it("puts the current state first, then the workflow, and says why a move is not possible", () => {
    expect(moves(READY).map(({ state, current, blocked }) => [state.name, current, blocked])).toEqual([
      ["Ready", true, null],
      ["Ideas", false, "Cannot move here from Ready."],
      ["Implement", false, null],
      ["Review", false, "Cannot move here from Ready."],
      ["Done", false, "Cannot move here from Ready."],
      ["Cancelled", false, null],
    ]);
  });

  it("leaves Cancelled out where the workflow never goes there", () => {
    expect(moves(REVIEW).map(({ state }) => state.name)).not.toContain("Cancelled");
  });

  const arrivals = (...input: Parameters<typeof moves>) =>
    moves(...input).flatMap(({ state, arrival }) => arrival
      ? [[state.name, arrival.how, arrival.agent, arrival.otherMac].filter(Boolean).join(" ")] : []);
  const on = (run: Partial<PhoneRun>) => ({ runs: [{ ticketId: ticketId(1), ...run }] });
  const working = on({ label: "working" });

  it("tells before a move what it does with agents", () => {
    expect(arrivals(READY)).toEqual(["Implement new codex"]);
    expect(arrivals(REVIEW)).toEqual(["Implement new codex"]);
    expect(arrivals(READY, { activated: ["claude"] })).toEqual(["Implement new claude"]);
    expect(arrivals(READY, working)).toEqual(["Implement replace codex", "Cancelled stop claude"]);
    expect(arrivals(READY, on({ label: "failed" }))).toEqual(["Implement new codex"]);
  });

  it("leaves the agent at work where the workflow hands it the next step", () => {
    const handoff = [[READY, IMPLEMENT]] as const;
    expect(arrivals(READY, { ...working, handoff })[0]).toBe("Implement continue claude");
    expect(arrivals(READY, { ...on({ label: "failed" }), handoff })).toEqual(["Implement continue claude"]);
    expect(arrivals(READY, { handoff })).toEqual(["Implement new codex"]);
  });

  it("names the other Mac whose agent makes way", () => {
    expect(arrivals(READY, on({ otherMac: "Old Mac" }))).toEqual(["Implement replace codex Old Mac"]);
  });

  it("counts an agent added beside the workflow's own as neither replaced nor continued", () => {
    const handoff = [[READY, IMPLEMENT]] as const;
    expect(arrivals(READY, { ...on({ workflowRun: null }), handoff })[0]).toBe("Implement new codex");
  });

  it("does not promise an agent that will not start", () => {
    expect(arrivals(READY, {}, SITE)).toEqual([]);
    expect(arrivals(READY, {
      storyBindings: [binding(STORY, IMPLEMENT, { auto_start: true, prompt: "  " })],
    })).toEqual([]);
    expect(arrivals(DONE)).toEqual([]);
  });
});

describe("starting", () => {
  const start = (
    rows: PhoneTicketFieldsFragment[],
    options: Parameters<typeof sampleBoard>[1] = {},
  ) => {
    const { board, catalog } = sampleBoard(rows, options);
    return startOptions(board, catalog, ticketId(1));
  };

  it("offers both agents and suggests the stage's own, else the default", () => {
    expect(start([sampleTicket(1)])).toMatchObject({
      blocked: null, agents: ["claude", "codex"], suggestedAgent: "claude",
    });
    expect(start([sampleTicket(1, { state: IMPLEMENT })]).suggestedAgent).toBe("codex");
    expect(start([sampleTicket(1, { state: IMPLEMENT })], { activated: ["claude", "gemini"] }))
      .toMatchObject({ agents: ["claude"], suggestedAgent: "claude" });
    expect(start([sampleTicket(1)], { defaultAgent: "gemini" }).suggestedAgent).toBe("claude");
  });

  it("offers the model saved for the ticket, its closest parent or its state", () => {
    const { board, catalog } = sampleBoard([sampleTicket(1, { parent: 2 }), sampleTicket(2)]);
    const offer = (launchChoices: Partial<LaunchChoices>) => {
      const { savedModel, suggestedAgent } = startOptions(
        board, { ...catalog, launchChoices: { ...NO_LAUNCH_CHOICES, ...launchChoices } }, ticketId(1),
      );
      return [savedModel, suggestedAgent];
    };
    const saved = (provider: string, model: string) => ({ choice: { provider, model } }) as SavedLaunch;
    const stages = { [`${rawId("type", STORY)}:${rawId("state", IDEAS)}`]: saved("codex", "gpt-6.3-astra") };
    const parent = { [rawId("ticket", 2)]: saved("claude", "claude-opus-5-6") };
    expect(offer({})).toEqual([null, "claude"]);
    expect(offer({ stages })).toEqual(["GPT-6.3 Astra", "codex"]);
    expect(offer({ stages, tickets: parent })).toEqual(["Opus 5.6", "claude"]);
    expect(offer({ tickets: { ...parent, [rawId("ticket", 1)]: saved("codex", "gpt-6.3-astra") } }))
      .toEqual(["GPT-6.3 Astra", "codex"]);
  });

  it.each([
    ["the module has no folder", { module: SITE }, {},
      "Site has no folder on your Mac. Link one in Ticketry on the Mac."],
    ["the ticket is finished", { state: DONE }, {},
      "This ticket is Done. Move it back first to start an agent."],
    ["the ticket is cancelled", { state: CANCELLED }, {},
      "This ticket is Cancelled. Move it back first to start an agent."],
    ["an agent is on it", {}, { runs: [{ ticketId: ticketId(1) }] },
      "An agent is already on this ticket."],
    ["an agent is on it elsewhere", {}, { runs: [{ ticketId: ticketId(1), otherMac: "Old Mac" }] },
      "An agent is already on this ticket, on Old Mac."],
    ["no agent is turned on", {}, { activated: ["gemini"] },
      "No agent is turned on. Turn on Claude or Codex in Ticketry on the Mac."],
    ["the state has no agent", { type: BUG }, {},
      "No agent is set up for Ideas. Move the ticket first, or set one up in Ticketry on the Mac."],
  ])("says why not when %s", (_case, ticket, options, reason) => {
    expect(start([sampleTicket(1, ticket)], options).blocked).toBe(reason);
  });

  it("lets a failed ticket start again", () => {
    expect(start([sampleTicket(1)], { runs: [{ ticketId: ticketId(1), label: "failed" }] }).blocked)
      .toBeNull();
  });

  it("warns about unfinished tickets it waits for, not about ones in Review", () => {
    const options = start([
      sampleTicket(1, { blockedBy: [2, 3, 4, 99] }),
      sampleTicket(2, { state: IMPLEMENT }),
      sampleTicket(3, { state: REVIEW }),
      sampleTicket(4, { state: DONE }),
    ]);
    expect(options.waitingFor.map(({ key }) => key)).toEqual(["SMP-2"]);
    expect(options.blocked).toBeNull();
  });

  it("offers Build it now only for a Story in Ideas without sub-tickets", () => {
    expect(start([sampleTicket(1)]).buildNow).toEqual({ targetState: "Implement" });
    expect(start([sampleTicket(1, { state: READY })]).buildNow).toBeNull();
    expect(start([sampleTicket(1, { type: BUG })]).buildNow).toBeNull();
    expect(start([sampleTicket(1), sampleTicket(2, { parent: 1 })]).buildNow).toBeNull();
  });

  it("counts the sub-tickets left to run, where the state allows running them", () => {
    const children = [
      sampleTicket(2, { parent: 1 }), sampleTicket(3, { parent: 1, state: READY }),
      sampleTicket(4, { parent: 1, state: REVIEW }), sampleTicket(5, { parent: 1, state: DONE }),
    ];
    expect(start([sampleTicket(1, { state: IMPLEMENT }), ...children]).group).toEqual({ count: 2 });
    expect(start([sampleTicket(1), ...children]).group).toBeNull();
    expect(start([sampleTicket(1, { state: IMPLEMENT }), ...children.slice(2)]).group).toBeNull();
  });

  it("says so when the ticket is gone", () => {
    expect(start([]).blocked).toBe("This ticket is no longer on the board.");
  });
});
