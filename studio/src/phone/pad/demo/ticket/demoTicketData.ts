import { useMemo, useSyncExternalStore } from "react";

import type { ActionResult } from "../../../data/phoneData";
import type { DemoMac } from "../../../demo/demoMac";
import { DEMO_STATES, demoId, type DemoTicket } from "../../../demo/demoTickets";
import { isFinishedState } from "../../../parts/boardSelectors";
import type { Finding, StartModel, TicketData } from "../../data/ticket/ticketData";
import { DEMO_HISTORY, DEMO_PLACES } from "./demoTicketFacts";

const TYPES = [
  { id: "story", name: "Story" },
  { id: "task", name: "Implementation" },
  { id: "bug", name: "Bug" },
];
const EFFORTS = [
  { id: "medium", name: "Medium" }, { id: "high", name: "High" }, { id: "xhigh", name: "Extra high" },
];
const MODELS: readonly StartModel[] = [
  { provider: "claude", model: "claude-opus-5-6", name: "Opus 5.6", efforts: EFFORTS },
  { provider: "claude", model: "claude-sonnet-5", name: "Sonnet 5", efforts: EFFORTS },
  { provider: "codex", model: "gpt-6-codex", name: "GPT-6 Codex", efforts: EFFORTS },
];
const DONE = { ok: true, value: undefined } as const;

/**
 * One ticket's edits, on the demo Mac's own board. `situation.ticket` makes it
 * refuse or meet a change made on the Mac: see `ticketScenarios`.
 */
export function demoTicketData(mac: DemoMac): TicketData {
  let nextNumber = 980;
  /** The Mac refuses the next change with these words. */
  const refusal = () => {
    if (mac.situation.ticket !== "refuses") return null;
    mac.situation.ticket = undefined;
    return { ok: false, message: "Your Mac did not answer. It may have worked, so check before trying again." } as const;
  };
  const after = async <T>(act: () => ActionResult<T>): Promise<ActionResult<T>> => {
    await new Promise((resolve) => setTimeout(resolve, mac.pace.answer));
    return refusal() ?? act();
  };
  const find = (id: string) => mac.read().tickets.find((ticket) => ticket.id === id);
  const edit = (id: string, change: Partial<DemoTicket>) =>
    after(() => {
      mac.change({
        tickets: mac.read().tickets.map((ticket) => ticket.id === id ? { ...ticket, ...change } : ticket),
      });
      return DONE;
    });
  const useMac = () => useSyncExternalStore(mac.subscribe, mac.read);

  return {
    useTicketTypes: () => TYPES,
    useStartChoices(ticketId) {
      const { tickets, modules } = useMac();
      return useMemo(() => {
        const ticket = tickets.find(({ id }) => id === ticketId);
        const module = modules.find(({ id }) => id === ticket?.moduleId);
        return {
          blocked: module?.folderLinked
            ? null
            : `${module?.name ?? "Its module"} has no folder on your Mac. Link one in Ticketry on the Mac.`,
          stageBlocked: ticket?.stateId === "tickets"
            ? "No agent is set up for Tickets. Move the ticket first, or set one up in Ticketry on the Mac."
            : null,
          models: MODELS,
        };
      }, [tickets, modules, ticketId]);
    },
    useHistory(_ticketId, limit) {
      return useMemo(() => ({
        status: "ready",
        value: { lines: DEMO_HISTORY().slice(0, limit), hasOlder: DEMO_HISTORY().length > limit },
      }), [limit]);
    },
    useFindings(ticketId) {
      const { tickets } = useMac();
      return useMemo(() => {
        const story = tickets.find(({ id }) => id === ticketId);
        if (story?.stateId !== "review" || story.typeId !== "story") return null;
        const value = tickets.filter(({ parentId }) => parentId === ticketId).map((ticket): Finding => {
          const state = DEMO_STATES.find(({ id }) => id === ticket.stateId);
          return {
            id: ticket.id, key: ticket.key, name: ticket.name, state: state ?? null,
            location: DEMO_PLACES[ticket.key] ?? null,
            queued: ticket.stateId === "implement", settled: isFinishedState(state),
          };
        });
        return { status: "ready", value };
      }, [tickets, ticketId]);
    },
    useEarlierRuns(ticketId) {
      const { endedRuns } = useMac();
      return useMemo(() => ({
        status: "ready",
        value: endedRuns.filter((run) => run.ticketId === ticketId).map((run) => ({
          run,
          model: run.agent === "codex" ? "GPT-6 Codex" : "Opus 5.6",
          endedAt: run.since,
          how: "ended" as const,
          resumable: !run.chat,
        })),
      }), [endedRuns, ticketId]);
    },

    rename: ({ ticketId, name }) => edit(ticketId, { name }),
    async describe({ ticketId, draft }) {
      const result = await after(() => {
        const now = find(ticketId)?.description ?? "";
        if (now !== draft.startedFrom && now !== draft.text) return { ok: true, value: now };
        mac.change({
          tickets: mac.read().tickets.map((ticket) =>
            ticket.id === ticketId ? { ...ticket, description: draft.text } : ticket),
        });
        return { ok: true, value: null };
      });
      if (!result.ok) return { ok: false, message: result.message };
      return result.value === null
        ? { ok: true }
        : { ok: false, changed: { text: result.value, version: null } };
    },
    setType: ({ ticketId, typeId }) => edit(ticketId, { typeId }),
    setParent: ({ ticketId, parentId }) => {
      const parent = find(parentId);
      return edit(ticketId, parent
        ? { parentId, moduleId: parent.moduleId }
        : { parentId: null, moduleId: parentId });
    },
    reorder: ({ ticketId, place }) => after(() => {
      const { tickets } = mac.read();
      const moved = find(ticketId)!;
      const others = tickets.filter((ticket) => ticket !== moved);
      const at = place.afterId
        ? others.findIndex(({ id }) => id === place.afterId)
        : others.findIndex(({ id }) => id === place.beforeId) + 1;
      mac.change({ tickets: [...others.slice(0, at), moved, ...others.slice(at)] });
      return DONE;
    }),
    addBlocker: ({ ticketId, blockerId }) =>
      edit(ticketId, { blockedBy: [...(find(ticketId)?.blockedBy ?? []), blockerId] }),
    removeBlocker: ({ ticketId, blockerId }) =>
      edit(ticketId, { blockedBy: (find(ticketId)?.blockedBy ?? []).filter((id) => id !== blockerId) }),
    addSubTicket: ({ parentId, typeId, name }) => after(() => {
      const number = nextNumber++;
      mac.change({
        tickets: [...mac.read().tickets, {
          id: demoId(number), key: `TKT-${number}`, name, typeId, parentId, description: "",
          moduleId: find(parentId)?.moduleId ?? null, stateId: "ideas", blockedBy: [],
        }],
      });
      return { ok: true, value: { ticketId: demoId(number) } };
    }),
    remove: ({ ticketId }) => after(() => {
      mac.change({ tickets: mac.read().tickets.filter(({ id }) => id !== ticketId) });
      return DONE;
    }),
    cancelFinding: ({ findingId }) => edit(findingId, { stateId: "cancelled" }),
    resume: ({ ticketId, runId }) => after(() => {
      const { endedRuns } = mac.read();
      const ended = endedRuns.find(({ id }) => id === runId);
      const id = `${runId}-again`;
      mac.change({ endedRuns: endedRuns.filter((run) => run !== ended) });
      mac.addRun(Number(ticketId.slice(2)), "working", 0, { id, agent: ended?.agent ?? "claude", chat: false });
      return { ok: true, value: { runId: id } };
    }),
  };
}
