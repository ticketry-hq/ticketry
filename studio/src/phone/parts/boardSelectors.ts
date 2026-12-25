import type {
  PhoneBoard,
  PhoneConversation,
  PhoneModule,
  PhoneRun,
  PhoneState,
  PhoneTicket,
  RunLabel,
} from "../data/phoneData";
import {
  conversationSubject,
  subjectKey,
  subjectModuleId,
  subjectOf,
  type RunSubject,
} from "./runSubject";

/** What a run's label reads as. The order is the order Now lists them in. */
export const RUN_WORDS: Readonly<Record<RunLabel, string>> = {
  question: "Question",
  permission: "Permission",
  failed: "Failed",
  result: "Check result",
  starting: "Starting…",
  working: "Working",
};

export const ENDED_WORDS: Readonly<Record<NonNullable<PhoneConversation["ended"]>, string>> = {
  ended: "Ended",
  lost: "Lost",
  failed: "Failed",
};

const NOW_ORDER = Object.keys(RUN_WORDS) as RunLabel[];

/** The agent stopped and only a person can move it on. */
export const isWaiting = (run: PhoneRun) => run.label === "question" || run.label === "permission";

const EARLIER_AFTER_MS = 24 * 60 * 60_000;

/** A failure or result a day old is still to be looked at, but it is not news. */
export function isEarlier(run: PhoneRun, now = Date.now()): boolean {
  return (run.label === "failed" || run.label === "result")
    && now - Date.parse(run.since) > EARLIER_AFTER_MS;
}

/** Waiting for you first, the longest wait on top; then by what needs a look. */
export function compareNow(a: PhoneRun, b: PhoneRun): number {
  const waitingFirst = Number(isWaiting(b)) - Number(isWaiting(a));
  if (waitingFirst) return waitingFirst;
  if (!isWaiting(a) && a.label !== b.label) {
    return NOW_ORDER.indexOf(a.label) - NOW_ORDER.indexOf(b.label);
  }
  return Date.parse(a.since) - Date.parse(b.since);
}

export interface NowItem {
  readonly run: PhoneRun;
  readonly subject: RunSubject;
}

/** Every run that has not ended, in one module or (null) everywhere. */
export function nowItems(board: PhoneBoard, moduleId: string | null): NowItem[] {
  const items: NowItem[] = [];
  const add = (run: PhoneRun, subject: RunSubject | null) => {
    if (subject && (moduleId === null || subjectModuleId(subject) === moduleId)) {
      items.push({ run, subject });
    }
  };
  for (const run of board.runByTicket.values()) add(run, subjectOf(board, run));
  for (const one of board.conversations) if (!one.ended) add(one.run, conversationSubject(one));
  return items.sort((a, b) => compareNow(a.run, b.run));
}

/** One module's conversations, or (null) those of every module the Mac shows. */
export function listedConversations(
  board: PhoneBoard,
  moduleId: string | null,
): readonly PhoneConversation[] {
  const shown = moduleId ? new Set([moduleId]) : new Set(board.modules.map(({ id }) => id));
  return board.conversations.filter((one) => shown.has(one.moduleId));
}

export function isFinished(board: PhoneBoard, ticket: PhoneTicket): boolean {
  return isFinishedState(board.stateById.get(ticket.stateId));
}

export function isFinishedState(state: PhoneState | undefined): boolean {
  return state?.group === "completed" || state?.group === "cancelled";
}

/** Unfinished tickets this one waits for. */
export function openBlockers(board: PhoneBoard, ticket: PhoneTicket): PhoneTicket[] {
  return ticket.blockedBy.flatMap((id) => {
    const blocker = board.ticketById.get(id);
    return blocker && !isFinished(board, blocker) ? [blocker] : [];
  });
}

/**
 * A sub-ticket is listed under its parent, not beside it, while the parent is
 * open in the same module. Otherwise it would be listed nowhere.
 */
function isUnderItsParent(board: PhoneBoard, ticket: PhoneTicket): boolean {
  const parent = ticket.parentId ? board.ticketById.get(ticket.parentId) : undefined;
  return !!parent && parent.moduleId === ticket.moduleId && !isFinished(board, parent);
}

export interface StateGroup {
  readonly state: PhoneState;
  readonly tickets: readonly PhoneTicket[];
}

/** One module's tickets under their states, in workflow order, empty states left out. */
export function stateGroups(board: PhoneBoard, moduleId: string): StateGroup[] {
  const byState = new Map<string, PhoneTicket[]>();
  for (const ticket of board.tickets) {
    if (ticket.moduleId !== moduleId) continue;
    if (!isFinished(board, ticket) && isUnderItsParent(board, ticket)) continue;
    const list = byState.get(ticket.stateId);
    if (list) list.push(ticket);
    else byState.set(ticket.stateId, [ticket]);
  }
  return board.states.flatMap((state) => {
    const tickets = byState.get(state.id);
    return tickets ? [{ state, tickets }] : [];
  });
}

export interface ModuleCounts {
  open: number;
  active: number;
  waiting: number;
}

/** One pass over the board for every tab and module row. */
export function moduleCounts(
  board: PhoneBoard,
  modules: readonly PhoneModule[] = board.modules,
): ReadonlyMap<string, ModuleCounts> {
  const counts = new Map<string, ModuleCounts>(
    modules.map((module) => [module.id, { open: 0, active: 0, waiting: 0 }]),
  );
  for (const ticket of board.tickets) {
    const count = ticket.moduleId ? counts.get(ticket.moduleId) : undefined;
    if (count && !isFinished(board, ticket)) count.open += 1;
  }
  for (const { run, subject } of nowItems(board, null)) {
    const count = counts.get(subjectModuleId(subject) ?? "");
    if (!count) continue;
    if (!isEarlier(run)) count.active += 1;
    if (isWaiting(run)) count.waiting += 1;
  }
  return counts;
}

export function waitingCount(board: PhoneBoard): number {
  return nowItems(board, null).filter(({ run }) => isWaiting(run)).length;
}

/** The next agent waiting for a person that this phone can answer. */
export function nextWaiting(board: PhoneBoard, except: RunSubject): RunSubject | null {
  const next = nowItems(board, null).find(({ run, subject }) =>
    subjectKey(subject) !== subjectKey(except) && isWaiting(run) && run.chat && !run.otherMac);
  return next?.subject ?? null;
}
