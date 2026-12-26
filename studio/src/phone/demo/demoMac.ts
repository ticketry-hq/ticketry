import {
  onlyRun,
  type ActionFailure,
  type ActionResult,
  type Arrival,
  type BoardView,
  type Connection,
  type Loaded,
  type PhoneActions,
  type PhoneConversation,
  type PhoneModule,
  type PhoneRun,
  type RunLabel,
} from "../data/phoneData";
import type { ConversationEntry, RunConversation } from "../link/runConversation";
import { DEMO_CHATS, DEMO_STEPS, entries } from "./demoChats";
import { demoConversation } from "./demoConversations";
import {
  AUTO_START,
  DEMO_MODULES,
  HANDS_OVER,
  demoBoard,
  demoId,
  demoTickets,
  type DemoTicket,
} from "./demoTickets";

/** How long the demo Mac takes, in milliseconds. */
export interface DemoPace {
  readonly answer: number;
  readonly start: number;
  readonly step: number;
}

export const REAL_PACE: DemoPace = { answer: 450, start: 1_100, step: 2_200 };

export interface DemoState {
  readonly modules: readonly PhoneModule[];
  /** Those whose tab the person hid on the Mac. */
  readonly hiddenModules: readonly PhoneModule[];
  readonly tickets: readonly DemoTicket[];
  readonly runs: ReadonlyMap<string, PhoneRun>;
  /** Live runs beside the one their ticket shows, the oldest first. */
  readonly moreRuns: readonly PhoneRun[];
  /** Runs that are over, the newest first. */
  readonly endedRuns: readonly PhoneRun[];
  /** The newest first. */
  readonly conversations: readonly PhoneConversation[];
  readonly chats: Readonly<Record<string, RunConversation>>;
  /** Why a chat cannot be read here yet; one that was read before stays. Try again clears it. */
  readonly unreadChats: Readonly<Record<string, Exclude<Loaded<RunConversation>, { status: "ready" }>>>;
  /** Those turned on. */
  readonly agents: readonly ("claude" | "codex")[];
  readonly connection: Connection;
  /** Null when the board is there. */
  readonly boardProblem: "loading" | "failed" | null;
}

type ActionName = keyof PhoneActions;

/**
 * A Mac made of invented data. It behaves as the approved design's script
 * does: a start reads Starting, then Working; an answer sends the agent on; a
 * stop ends it. The demo page and the screen tests share it.
 */
export class DemoMac {
  readonly name = "Studio Mac";
  /** Every request received, for tests that care which id it carried. */
  readonly calls: { action: ActionName; input: Record<string, unknown> }[] = [];

  /** The Mac takes replies, and cannot say yet whether the agent got them. */
  holdsReplies = false;

  readonly readChats = new Set<string>();

  /** What the iPad's parts should show, such as `changes: "conflict"`. Their own demo data reads it. */
  readonly situation: { ticket?: string; documents?: string; changes?: string; workflow?: string } = {};

  private state: DemoState;
  private readonly listeners = new Set<() => void>();
  private readonly failures = new Map<ActionName, ActionFailure>();
  private readonly seen = new Set<string>();
  /** The conversation each request id started. */
  private readonly started = new Map<string, string>();
  private nextNumber = 960;
  private nextRun = 1;

  constructor(readonly pace: DemoPace = REAL_PACE) {
    this.state = {
      modules: DEMO_MODULES,
      hiddenModules: [],
      tickets: demoTickets(),
      runs: new Map(),
      moreRuns: [],
      endedRuns: [],
      conversations: [],
      chats: {},
      unreadChats: {},
      agents: ["claude", "codex"],
      connection: { state: "live" },
      boardProblem: null,
    };
  }

  readonly read = () => this.state;
  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  change(next: Partial<DemoState>): void {
    this.state = { ...this.state, ...next };
    this.listeners.forEach((listener) => listener());
  }

  /** The next request of this kind is refused with these words. */
  failNext(action: ActionName, message: string, over: Partial<ActionFailure> = {}): void {
    this.failures.set(action, { ...over, ok: false, message });
  }

  setRun(ticketNumber: number, label: RunLabel, minutes: number, over: Partial<PhoneRun> = {}): string {
    const ticketId = demoId(ticketNumber);
    const id = over.id ?? `run-${ticketNumber}`;
    const since = new Date(Date.now() - minutes * 60_000 - 5_000).toISOString();
    const run = onlyRun({ id, ticketId, agent: "claude", label, since, otherMac: null, chat: true, ...over });
    this.change({ runs: new Map(this.state.runs).set(ticketId, run) });
    return id;
  }

  /** One more live run on a ticket, beside the one it shows. */
  addRun(ticketNumber: number, label: RunLabel, minutes: number, over: Partial<PhoneRun> & { id: string }): string {
    const shown = this.state.runs.get(demoId(ticketNumber));
    const id = this.setRun(ticketNumber, label, minutes, over);
    const added = this.state.runs.get(demoId(ticketNumber))!;
    if (shown) {
      this.change({
        runs: new Map(this.state.runs).set(demoId(ticketNumber), shown),
        moreRuns: [...this.state.moreRuns, added],
      });
    }
    return id;
  }

  /** Every live run of a ticket, the oldest first. */
  runsOf(ticketId: string): readonly PhoneRun[] {
    const shown = this.state.runs.get(ticketId);
    return [...shown ? [shown] : [], ...this.state.moreRuns.filter((run) => run.ticketId === ticketId)];
  }

  setChat(runId: string, chat: RunConversation): void {
    const sequence = (this.state.chats[runId]?.sequence ?? 0) + 1;
    this.change({ chats: { ...this.state.chats, [runId]: { ...chat, sequence } } });
  }

  /** Adds to a run's chat, as the agent or the person would. */
  append(runId: string, lines: readonly ConversationEntry[], over: Partial<RunConversation> = {}): void {
    const chat = this.state.chats[runId];
    if (chat) this.setChat(runId, { ...chat, entries: [...chat.entries, ...lines], ...over });
  }

  board(): BoardView {
    const { boardProblem, modules, hiddenModules, tickets, runs, conversations } = this.state;
    if (boardProblem === "loading") return { status: "loading" };
    if (boardProblem === "failed") {
      return { status: "failed", message: "Studio Mac did not answer. Check that it is awake and that Ticketry is open." };
    }
    return { status: "ready", board: demoBoard(modules, tickets, runs, conversations, hiddenModules) };
  }

  readonly actions: PhoneActions = {
    start: ({ requestId, ticketId, agent, pick }) =>
      this.act("start", { requestId, ticketId, agent, ...(pick && { pick }) }, () => {
        const before = this.state.runs.get(ticketId);
        this.begin(ticketId, pick?.model?.provider ?? agent ?? "claude", pick?.note ?? null);
        // It works beside the one that is there, which the ticket showed until now.
        if (before && before.label !== "failed") {
          this.change({ moreRuns: [before, ...this.state.moreRuns] });
        }
      }),
    buildNow: ({ requestId, ticketId }) =>
      this.act("buildNow", { requestId, ticketId }, () => {
        this.place(ticketId, "implement");
        this.begin(ticketId, "claude");
      }),
    startGroup: ({ ticketId }) =>
      this.act("startGroup", { ticketId }, () => {
        const first = this.state.tickets.find(
          (ticket) => ticket.parentId === ticketId && !["review", "done"].includes(ticket.stateId),
        );
        if (first) this.begin(first.id, "claude");
      }),
    stop: ({ runId }) =>
      this.act("stop", { runId }, () => this.end(runId)),
    move: async ({ ticketId, stateId }) => {
      const arrival = this.arrival(ticketId, stateId);
      const result = await this.act("move", { ticketId, stateId }, () => {
        const run = this.state.runs.get(ticketId);
        this.place(ticketId, stateId);
        if (run && arrival?.how === "stop") this.end(run.id);
        else if (run && arrival?.how === "continue") this.goOn(run.id);
        else if (arrival) this.begin(ticketId, arrival.agent);
      });
      return result.ok ? { ok: true, value: { arrival } } : result;
    },
    captureIdea: async ({ moduleId, name, description }) => {
      const number = this.nextNumber;
      const result = await this.act("captureIdea", { moduleId, name, description }, () => {
        this.nextNumber += 1;
        this.change({
          tickets: [
            ...this.state.tickets,
            {
              id: demoId(number), key: `TKT-${number}`, name, description, moduleId,
              stateId: "ideas", typeId: "story", parentId: null, blockedBy: [],
            },
          ],
        });
      });
      return result.ok ? { ok: true, value: { ticketId: demoId(number) } } : result;
    },
    reply: async ({ requestId, runId, text }) => {
      const result = await this.act("reply", { requestId, runId, text }, () => {
        if (this.holdsReplies) return "later";
        this.append(runId, [{ ...entries(requestId, [["person", text]])[0] }]);
        this.goOn(runId);
      });
      return result.ok ? { ok: true, value: { confirmed: this.seen.has(requestId) } } : result;
    },
    answer: ({ requestId, runId, personRequestId, answer }) =>
      this.act("answer", { requestId, runId, personRequestId, answer }, () => {
        const said = "decision" in answer ? answer.decision : Object.values(answer.answers).join("\n");
        this.append(runId, entries(requestId, [["person", said]]), { request: null });
        this.goOn(runId);
      }),
    startConversation: async ({ requestId, moduleId, agent, text }) => {
      const input = { requestId, moduleId, agent, text };
      const result = await this.act("startConversation", input, () => {
        const id = `chat-new-${this.nextRun++}`;
        const one = demoConversation(id, "Untitled conversation", "starting", 0, {
          moduleId, agent: agent ?? "claude",
        });
        this.started.set(requestId, id);
        this.change({ conversations: [one, ...this.state.conversations] });
        this.setChat(id, { ...DEMO_CHATS.working(), entries: entries(requestId, [["person", text]]) });
        void wait(this.pace.start).then(() => this.goOn(id));
      });
      return result.ok ? { ok: true, value: { runId: this.started.get(requestId)! } } : result;
    },
    renameConversation: ({ runId, title }) =>
      this.act("renameConversation", { runId, title }, () => this.changeConversation(runId, { title })),
    closeConversation: ({ runId }) =>
      this.act("closeConversation", { runId }, () => this.change({
        conversations: this.state.conversations.filter(({ id }) => id !== runId),
      })),
    acknowledgeActivity: ({ runId }) =>
      this.act("acknowledgeActivity", { runId }, () =>
        this.changeConversation(runId, { outsideActivity: false })),
  };

  arrival(ticketId: string, stateId: string): Arrival | null {
    const ticket = this.state.tickets.find((other) => other.id === ticketId);
    const module = this.state.modules.find((other) => other.id === ticket?.moduleId);
    const run = this.state.runs.get(ticketId);
    const { agent, otherMac } = run ?? { agent: "", otherMac: null };
    if (stateId === "done" || stateId === "cancelled") {
      return run && run.label !== "failed" && !otherMac ? { how: "stop", agent, otherMac } : null;
    }
    if (!AUTO_START.has(stateId) || !module?.folderLinked) return null;
    if (run && HANDS_OVER.has(`${ticket?.stateId}>${stateId}`)) {
      return { how: "continue", agent, otherMac };
    }
    return run && run.label !== "failed"
      ? { how: "replace", agent: "claude", otherMac }
      : { how: "new", agent: "claude", otherMac: null };
  }

  private async act(
    action: ActionName,
    input: Record<string, unknown>,
    apply: () => void | "later",
  ): Promise<ActionResult> {
    this.calls.push({ action, input });
    await wait(this.pace.answer);
    const refusal = this.failures.get(action);
    if (refusal) {
      this.failures.delete(action);
      return refusal;
    }
    const requestId = input.requestId as string | undefined;
    // The Mac takes each request once, however often it arrives.
    if (requestId && this.seen.has(requestId)) return { ok: true, value: undefined };
    if (apply() !== "later" && requestId) this.seen.add(requestId);
    return { ok: true, value: undefined };
  }

  private end(runId: string): void {
    const runs = new Map(this.state.runs);
    let moreRuns = this.state.moreRuns;
    const ended = [...runs.values(), ...moreRuns].find(({ id }) => id === runId);
    for (const [ticketId, run] of runs) {
      if (run.id !== runId) continue;
      const next = moreRuns.find((other) => other.ticketId === ticketId);
      if (next) runs.set(ticketId, next);
      else runs.delete(ticketId);
      moreRuns = moreRuns.filter((other) => other !== next);
    }
    this.change({
      runs,
      moreRuns: moreRuns.filter(({ id }) => id !== runId),
      ...(ended && {
        endedRuns: [{ ...ended, since: new Date().toISOString() }, ...this.state.endedRuns],
      }),
    });
    this.changeConversation(runId, { ended: "ended" });
    this.append(runId, [], { working: false, request: null });
  }

  private changeConversation(runId: string, next: Partial<PhoneConversation>): void {
    this.change({
      conversations: this.state.conversations.map((one) => one.id === runId ? { ...one, ...next } : one),
    });
  }

  private isLive(runId: string): boolean {
    return [...this.state.runs.values(), ...this.state.moreRuns].some((run) => run.id === runId)
      || this.state.conversations.some(({ id, ended }) => id === runId && !ended);
  }

  private place(ticketId: string, stateId: string): void {
    this.change({
      tickets: this.state.tickets.map((ticket) =>
        ticket.id === ticketId ? { ...ticket, stateId } : ticket,
      ),
    });
  }

  private begin(ticketId: string, agent: string, note: string | null = null): void {
    const number = Number(ticketId.slice(2));
    const id = this.setRun(number, "starting", 0, { id: `run-new-${this.nextRun++}`, agent });
    this.setChat(id, {
      ...DEMO_CHATS.working(),
      entries: note ? entries(id, [["person", note]]) : [],
    });
    void wait(this.pace.start).then(() => this.goOn(id));
  }

  /** The agent works through its steps, then reports a result. */
  private goOn(runId: string): void {
    if (!this.relabel(runId, "working")) return;
    this.append(runId, [], { working: true });
    void (async () => {
      for (const [at, line] of DEMO_STEPS.entries()) {
        await wait(this.pace.step);
        if (!this.isLive(runId)) return;
        const id = `${runId}-${this.state.chats[runId]?.sequence}-${at}`;
        this.append(runId, entries(id, [line]), { working: at < DEMO_STEPS.length - 1 });
      }
      this.relabel(runId, "result");
    })();
  }

  private relabel(runId: string, label: RunLabel): boolean {
    if (!this.isLive(runId)) return false;
    const beside = this.state.moreRuns.find(({ id }) => id === runId);
    if (beside) {
      const next = { ...beside, label, since: new Date().toISOString() };
      this.change({ moreRuns: this.state.moreRuns.map((run) => run === beside ? next : run) });
      return true;
    }
    const conversation = this.state.conversations.find(({ id }) => id === runId);
    const [ticketId, run] = [...this.state.runs.entries()].find(([, { id }]) => id === runId)
      ?? [null, conversation!.run];
    const next = onlyRun({ ...run, label, since: new Date().toISOString() });
    if (ticketId) this.change({ runs: new Map(this.state.runs).set(ticketId, next) });
    else this.changeConversation(runId, { run: next });
    return true;
  }
}

/** Zero still waits a turn, as any answer from a Mac does. */
const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
