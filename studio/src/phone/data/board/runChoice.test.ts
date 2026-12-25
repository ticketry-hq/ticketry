import { describe, expect, it } from "vitest";

import type { RawLifecycleState } from "../../../features/agents/status/types";
import { sampleId } from "../testing/sampleProject";
import { heldRuns, onAnotherMac, sampleRun } from "../testing/sampleRun";
import { runLabel, runsByTicket, runsOfTicket, sameRuns } from "./runChoice";

const ticket = sampleId("ticket", 1);
const chosen = (...runs: Parameters<typeof heldRuns>) => runsByTicket(heldRuns(...runs)).get(ticket);

describe("what a run needs from the person", () => {
  it.each<[RawLifecycleState, string]>([
    ["needs_input", "question"],
    ["permission_required", "permission"],
    ["error", "failed"],
    ["lost", "failed"],
    ["turn_complete", "result"],
    ["starting", "starting"],
    ["working", "working"],
    ["quiet", "working"],
    ["reconnecting", "working"],
    ["unknown", "working"],
  ])("reads %s as %s", (state, label) => expect(runLabel(state)).toBe(label));
});

describe("the one run a ticket shows", () => {
  it("is the one waiting for the person, however old", () => {
    expect(chosen(
      sampleRun("new", 1, { started_at: "2026-08-22T12:00:00Z" }),
      sampleRun("asks", 1, { state: "needs_input", started_at: "2026-08-22T09:00:00Z" }),
    )?.id).toBe("asks");
  });

  it("is a live one before a failed one, and the newest of equals", () => {
    expect(chosen(
      sampleRun("failed", 1, { state: "error", started_at: "2026-08-22T12:00:00Z" }),
      sampleRun("old", 1, { started_at: "2026-08-22T09:00:00Z" }),
      sampleRun("newer", 1, { started_at: "2026-08-22T10:30:00Z" }),
    )?.id).toBe("newer");
  });

  it("is none once it exited or was closed", () => {
    expect(chosen(
      sampleRun("ended", 1, { state: "exited" }),
      sampleRun("closed", 1, { state: "turn_complete", closed_at: "2026-08-22T10:00:00Z" }),
    )).toBeUndefined();
  });

  it("is no old failure after a later run ended well", () => {
    const failed = sampleRun("failed", 1, { state: "lost" });
    expect(chosen(failed)?.label).toBe("failed");
    expect(chosen(failed, sampleRun("later", 1, {
      state: "exited", started_at: "2026-08-22T11:00:00Z",
    }))).toBeUndefined();
  });

  it("is no lost run of another Mac, but is one of this Mac", () => {
    const lost = { state: "lost" } as const;
    expect(chosen(sampleRun("away", 1, { ...lost, board_location: onAnotherMac("Old Mac") })))
      .toBeUndefined();
    expect(chosen(sampleRun("here", 1, lost))?.id).toBe("here");
  });

  it("is never a plain shell, which has no agent", () => {
    expect(chosen(sampleRun("shell", 1, { scope: "shell", agent: null }))).toBeUndefined();
  });

  it("says where it runs, whether it can be read, and since when", () => {
    expect(chosen(sampleRun("away", 1, { board_location: onAnotherMac("Old Mac"), host: "terminal" })))
      .toEqual({
        id: "away", ticketId: ticket, agent: "claude", label: "working",
        since: "2026-08-22T10:05:00Z", otherMac: "Old Mac", chat: false,
        newestId: "away", workflowRun: null,
      });
    expect(chosen(sampleRun("here", 1))).toMatchObject({ otherMac: null, chat: true });
  });

  it("names the newest run and the workflow's own, when another needs the person more", () => {
    const workflow = { workflow_chat: true, started_at: "2026-08-22T11:00:00Z" };
    expect(chosen(
      sampleRun("asks", 1, { state: "needs_input" }),
      sampleRun("works", 1, { ...workflow, agent: "codex", board_location: onAnotherMac("Old Mac") }),
      sampleRun("before", 1, { workflow_chat: true, state: "error", started_at: "2026-08-22T09:00:00Z" }),
      sampleRun("ended", 1, { ...workflow, state: "exited", started_at: "2026-08-22T12:00:00Z" }),
    )).toMatchObject({
      id: "asks",
      newestId: "works",
      workflowRun: { agent: "codex", label: "working", otherMac: "Old Mac" },
    });
  });

  it("finds its ticket whichever way the Mac writes the id", () => {
    expect(chosen(sampleRun("compact", 1, { task_id: ticket.split("-").join("") }))?.id).toBe("compact");
  });
});

describe("every live run of a ticket", () => {
  const all = (...runs: Parameters<typeof heldRuns>) =>
    runsOfTicket(heldRuns(...runs), ticket).map(({ id }) => id);

  it("lists them the oldest first, without other tickets', shells and ended ones", () => {
    expect(all(
      sampleRun("second", 1, { started_at: "2026-08-22T11:00:00Z", agent: "codex" }),
      sampleRun("first", 1, { started_at: "2026-08-22T09:00:00Z" }),
      sampleRun("elsewhere", 2),
      sampleRun("shell", 1, { scope: "shell", agent: null }),
      sampleRun("over", 1, { state: "exited" }),
    )).toEqual(["first", "second"]);
  });

  it("keeps each ticket's history separate when following a shared checkout", () => {
    const child = sampleId("ticket", 2);
    const runs = heldRuns(
      sampleRun("question", 1, { state: "needs_input" }),
      sampleRun("failed", 2, { state: "error", started_at: "2026-08-22T09:00:00Z" }),
      sampleRun("more", 1, { started_at: "2026-08-22T11:00:00Z" }),
      sampleRun("elsewhere", 3),
    );
    expect(runsOfTicket(runs, [ticket, child]).map(({ id }) => id)).toEqual(["question", "more", "failed"]);
  });

  it("drops a failure that a later run made up for, as the board does", () => {
    const failed = sampleRun("failed", 1, { state: "error", started_at: "2026-08-22T09:00:00Z" });
    expect(all(failed)).toEqual(["failed"]);
    expect(all(failed, sampleRun("again", 1, { started_at: "2026-08-22T10:00:00Z" }))).toEqual(["again"]);
  });
});

it("redraws nothing for output alone", () => {
  const before = runsByTicket(heldRuns(sampleRun("run", 1)));
  expect(sameRuns(before, runsByTicket(heldRuns(sampleRun("run", 1, { output_sequence: 9 }))))).toBe(true);
  expect(sameRuns(before, runsByTicket(heldRuns(sampleRun("run", 1, { state: "needs_input" }))))).toBe(false);
  expect(sameRuns(before, new Map())).toBe(false);
});
