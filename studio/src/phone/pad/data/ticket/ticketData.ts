import type {
  ActionResult,
  Loaded,
  PhoneRun,
  PhoneState,
} from "../../../data/phoneData";
import type { TextDraft } from "../../../parts/unsentText";
import type { SaveTextResult } from "../../editor/TextEditor";

export interface TicketType {
  readonly id: string;
  readonly name: string;
}

/** Between which two rows of a list a ticket goes. Null is that end of the list. */
export interface OrderPlace {
  readonly beforeId: string | null;
  readonly afterId: string | null;
}

export interface HistoryLine {
  readonly id: string;
  readonly at: string;
  /** `Moved from Ideas to Implement`. */
  readonly text: string;
  /** Who or which Mac, when the Mac wrote it down. */
  readonly by: string | null;
}

export interface TicketHistoryPage {
  readonly lines: readonly HistoryLine[];
  readonly hasOlder: boolean;
}

export interface Finding {
  readonly id: string;
  readonly key: string;
  readonly name: string;
  readonly state: PhoneState | null;
  /** Null when its text names no place. */
  readonly location: {
    readonly path: string;
    readonly lineStart: number;
    readonly lineEnd: number;
  } | null;
  /** Waits for an agent to fix it. */
  readonly queued: boolean;
  /** Fixed or cancelled. */
  readonly settled: boolean;
}

export interface EarlierRun {
  readonly run: PhoneRun;
  /** `Opus 5.6`, or null when the Mac did not note it. */
  readonly model: string | null;
  readonly endedAt: string;
  readonly how: "ended" | "failed" | "lost";
  readonly resumable: boolean;
}

export interface StartModel {
  readonly provider: "claude" | "codex";
  readonly model: string;
  readonly name: string;
  readonly efforts: readonly { readonly id: string; readonly name: string }[];
}

/** What a start on a ticket can be here, beside what the phone offers. */
export interface StartChoices {
  /** Null when at least a chat can start, also beside an agent that is already on it. */
  readonly blocked: string | null;
  /** Why its state's own work cannot start, so only a chat can. */
  readonly stageBlocked: string | null;
  readonly models: readonly StartModel[];
}

/** One whole ticket: what the phone app does not show of it, and every change to it. */
export interface TicketData {
  /** Hooks: call them unconditionally, as any React hook. */
  useTicketTypes(): readonly TicketType[];
  useStartChoices(ticketId: string): StartChoices;
  /** The newest first. */
  useHistory(ticketId: string, limit: number): Loaded<TicketHistoryPage>;
  /** Null unless it is a Story in Review. Cancelled findings stay listed. */
  useFindings(ticketId: string): Loaded<readonly Finding[]> | null;
  /** The newest first. */
  useEarlierRuns(ticketId: string): Loaded<readonly EarlierRun[]>;

  rename(input: { ticketId: string; name: string }): Promise<ActionResult>;
  /** Reads the ticket again first, and does not replace a text the draft did not start from. */
  describe(input: { ticketId: string; draft: TextDraft }): Promise<SaveTextResult>;
  setType(input: { ticketId: string; typeId: string }): Promise<ActionResult>;
  /** Under another ticket, or at the top of a module. */
  setParent(input: { ticketId: string; parentId: string }): Promise<ActionResult>;
  reorder(input: { ticketId: string; place: OrderPlace }): Promise<ActionResult>;
  addBlocker(input: { ticketId: string; blockerId: string }): Promise<ActionResult>;
  removeBlocker(input: { ticketId: string; blockerId: string }): Promise<ActionResult>;
  /** The same name again, while it is not known whether it arrived, is a retry. */
  addSubTicket(input: {
    parentId: string;
    typeId: string;
    name: string;
  }): Promise<ActionResult<{ ticketId: string }>>;
  remove(input: { ticketId: string }): Promise<ActionResult>;
  cancelFinding(input: { findingId: string }): Promise<ActionResult>;
  /** A retry keeps its `requestId`, so it cannot resume twice. */
  resume(input: {
    requestId: string;
    ticketId: string;
    runId: string;
  }): Promise<ActionResult<{ runId: string }>>;
}
