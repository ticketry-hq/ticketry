/**
 * Everything the phone's screens may know and do.
 *
 * Screens read this contract and nothing else: they never import Apollo,
 * GraphQL documents, the phone link or a desktop module. `LivePhoneData`
 * supplies it from the paired Mac; tests and the demo page supply invented
 * data.
 */
import { createContext, useContext, type ComponentType, type ReactNode } from "react";

import type { PersonAnswer, RunConversation } from "../link/runConversation";

export interface PhoneState {
  readonly id: string;
  readonly name: string;
  readonly group: string;
  readonly color: string;
}

export interface PhoneModule {
  readonly id: string;
  readonly name: string;
  /** False when the Mac has no folder for it, so no agent can work there. */
  readonly folderLinked: boolean;
}

export interface PhoneTicket {
  readonly id: string;
  /** `CDN-3980`. */
  readonly key: string;
  readonly name: string;
  readonly stateId: string;
  readonly typeId: string;
  readonly moduleId: string | null;
  readonly parentId: string | null;
  /** Tickets this one waits for, finished or not. */
  readonly blockedBy: readonly string[];
}

/** What a run needs from the person, in the order Now sorts them. */
export type RunLabel = "question" | "permission" | "failed" | "result" | "starting" | "working";

export interface PhoneRun {
  readonly id: string;
  /** Null for a conversation, which belongs to its module alone. */
  readonly ticketId: string | null;
  readonly agent: "claude" | "codex" | string;
  readonly label: RunLabel;
  /** When it entered this label; RFC 3339. */
  readonly since: string;
  /** Runs on another Mac: status only, no chat, reply or stop. */
  readonly otherMac: string | null;
  /** False for a terminal run: status and Stop only. */
  readonly chat: boolean;
  /** The ticket's newest run. This one is shown when it needs the person more. */
  readonly newestId: string;
  /** The run a move acts on: it takes the next step or makes way for a new one. Often this one. */
  readonly workflowRun: Pick<PhoneRun, "id" | "agent" | "label" | "otherMac"> | null;
}

/** A run with no other beside it on its ticket. */
export const onlyRun = (run: Omit<PhoneRun, "newestId" | "workflowRun">): PhoneRun => ({
  ...run,
  newestId: run.id,
  workflowRun: { id: run.id, agent: run.agent, label: run.label, otherMac: run.otherMac },
});

/** A chat with an agent that belongs to a module and to no ticket. */
export interface PhoneConversation {
  /** Its run's id: a conversation is one run and is never folded with another. */
  readonly id: string;
  readonly title: string;
  readonly moduleId: string;
  /** Once it has ended, `since` is when that was and the label means nothing. */
  readonly run: PhoneRun;
  readonly ended: "ended" | "lost" | "failed" | null;
  /** The agent worked in it outside Ticketry since the person last opened it. */
  readonly outsideActivity: boolean;
}

export interface PhoneBoard {
  readonly projectName: string;
  /** Visible modules in the person's own order. */
  readonly modules: readonly PhoneModule[];
  /** In the same order, also those hidden on the Mac. Archived ones are absent. */
  readonly allModules: readonly PhoneModule[];
  /** Workflow order. */
  readonly states: readonly PhoneState[];
  /** Every ticket that is not archived, in rank order. */
  readonly tickets: readonly PhoneTicket[];
  readonly ticketById: ReadonlyMap<string, PhoneTicket>;
  readonly childrenOf: ReadonlyMap<string, readonly PhoneTicket[]>;
  readonly stateById: ReadonlyMap<string, PhoneState>;
  readonly moduleById: ReadonlyMap<string, PhoneModule>;
  /** The one run each ticket shows, already chosen; ended runs are absent. */
  readonly runByTicket: ReadonlyMap<string, PhoneRun>;
  /** Of every module: live ones first, the newest first in each half. Closed ones are absent. */
  readonly conversations: readonly PhoneConversation[];
  readonly conversationById: ReadonlyMap<string, PhoneConversation>;
}

export type BoardView =
  | { readonly status: "loading" }
  | { readonly status: "failed"; readonly message: string }
  | { readonly status: "ready"; readonly board: PhoneBoard };

export type Connection =
  | { readonly state: "connecting" }
  | { readonly state: "live" }
  /** Read only: the last known board stays on screen. */
  | { readonly state: "offline"; readonly since: string }
  | { readonly state: "removed" }
  | { readonly state: "needs_update" };

export interface TicketDetail {
  readonly ticketId: string;
  readonly description: string;
}

/**
 * What a move does with agents when the ticket arrives. `otherMac` names the
 * Mac of the agent it replaces or continues, when that is not this one.
 */
export type Arrival =
  /** `agent` is the one Ticketry starts. */
  | { readonly how: "new" | "replace"; readonly agent: "claude" | "codex"; readonly otherMac: string | null }
  /** `agent` is the one on the ticket: it takes the next step, or is stopped. */
  | { readonly how: "continue" | "stop"; readonly agent: string; readonly otherMac: string | null };

export interface MoveOption {
  readonly state: PhoneState;
  readonly current: boolean;
  /** Null when allowed; otherwise why not, in plain words. */
  readonly blocked: string | null;
  /** Null when it leaves agents alone. */
  readonly arrival: Arrival | null;
}

export interface StartOptions {
  /** Null when a start is possible; otherwise why not, in plain words. */
  readonly blocked: string | null;
  /** Unfinished tickets this one waits for. A warning, never a stop. */
  readonly waitingFor: readonly PhoneTicket[];
  readonly agents: readonly ("claude" | "codex")[];
  readonly suggestedAgent: "claude" | "codex";
  /** The model saved for this ticket on the Mac, which a start uses unless the person picks an agent. */
  readonly savedModel: string | null;
  /** Present for a Story in Ideas with no sub-tickets. */
  readonly buildNow: { readonly targetState: string } | null;
  /** Present when it has open sub-tickets that can run one at a time. */
  readonly group: { readonly count: number } | null;
}

export interface ConversationOptions {
  /** Null when one can start in the module; otherwise why not, in plain words. */
  readonly blocked: string | null;
  readonly agents: readonly ("claude" | "codex")[];
}

export interface ActionFailure {
  readonly ok: false;
  readonly message: string;
  /** The Mac settled this request id for good: another try needs a new one. */
  readonly spent?: true;
  /** Build it now moved the ticket before it failed: from here it starts like any other. */
  readonly moved?: true;
}

export type ActionResult<T = void> = { readonly ok: true; readonly value: T } | ActionFailure;

/** What a person picks for one start beside its agent. */
export interface StartPick {
  /** Null is the usual one. */
  readonly model: {
    readonly provider: "claude" | "codex";
    readonly model: string;
    readonly reasoning?: string;
  } | null;
  /** Leaves out what the ticket's state tells an agent to do. */
  readonly justChat: boolean;
  /** The person's own words for the agent. */
  readonly note: string | null;
}

/** A write that could act twice takes a caller-made `requestId`, so a retry cannot. */
export interface PhoneActions {
  /** With no `agent`, the one set for the ticket's state. */
  start(input: {
    requestId: string;
    ticketId: string;
    agent: "claude" | "codex" | null;
    pick?: StartPick;
  }): Promise<ActionResult>;
  buildNow(input: { requestId: string; ticketId: string }): Promise<ActionResult>;
  /** Runs the open sub-tickets one after another. */
  startGroup(input: { ticketId: string }): Promise<ActionResult>;
  stop(input: { runId: string }): Promise<ActionResult>;
  move(input: {
    ticketId: string;
    stateId: string;
  }): Promise<ActionResult<Pick<MoveOption, "arrival">>>;
  /** The same words again, while it is not known whether they arrived, are a retry. */
  captureIdea(input: {
    moduleId: string;
    name: string;
    description: string;
  }): Promise<ActionResult<{ ticketId: string }>>;
  /**
   * Not `confirmed`: the Mac has the reply, and may still fail to give it to the
   * agent. The same request again says what became of it, and never sends it twice.
   */
  reply(input: {
    requestId: string;
    runId: string;
    text: string;
  }): Promise<ActionResult<{ confirmed: boolean }>>;
  answer(input: {
    requestId: string;
    runId: string;
    personRequestId: string;
    answer: PersonAnswer;
  }): Promise<ActionResult>;
  /**
   * With no `agent`, the Mac's default. The board has the conversation once
   * this answers, ended when a repeat finds that it ran and is over.
   */
  startConversation(input: {
    requestId: string;
    moduleId: string;
    agent: "claude" | "codex" | null;
    text: string;
  }): Promise<ActionResult<{ runId: string }>>;
  renameConversation(input: { runId: string; title: string }): Promise<ActionResult>;
  /** Takes it off the list here and on the Mac, and stops its agent when that still runs. */
  closeConversation(input: { runId: string }): Promise<ActionResult>;
  /** The person has seen what happened outside Ticketry. */
  acknowledgeActivity(input: { runId: string }): Promise<ActionResult>;
}

export type Loaded<T> =
  | { readonly status: "loading" }
  | { readonly status: "failed"; readonly message: string }
  | { readonly status: "ready"; readonly value: T };

export interface PhoneData {
  readonly macId: string;
  readonly macName: string;
  readonly board: BoardView;
  readonly connection: Connection;
  readonly actions: PhoneActions;
  retry(): void;
  /** Forgets the Mac and returns to pairing. */
  disconnect(): Promise<void>;
  moveOptions(ticketId: string): readonly MoveOption[];
  startOptions(ticketId: string): StartOptions;
  conversationOptions(moduleId: string): ConversationOptions;
  /** Hooks: call them unconditionally, as any React hook. */
  useTicketDetail(ticketId: string): Loaded<TicketDetail>;
  /** Every live run of a ticket or a shared checkout, oldest first per ticket. */
  useTicketRuns(tickets: string | readonly string[]): readonly PhoneRun[];
  /** Follows the chat while mounted and the page is visible. */
  useConversation(runId: string | null): Loaded<RunConversation>;
  /** Supplies what only the layouts with a left column show. Its code loads when it is first drawn. */
  readonly PadData: ComponentType<{ children: ReactNode }>;
}

const PhoneDataContext = createContext<PhoneData | null>(null);

export const PhoneDataProvider = PhoneDataContext.Provider;

export function usePhoneData(): PhoneData {
  const data = useContext(PhoneDataContext);
  if (!data) throw new Error("PhoneDataProvider is missing.");
  return data;
}
