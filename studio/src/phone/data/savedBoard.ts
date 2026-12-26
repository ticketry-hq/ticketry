/**
 * The last board this phone saw, so it opens to something while the Mac
 * sleeps. Read only, and never the authority: a live answer replaces it.
 */
import {
  readAgentStatusHolding,
  replaceAgentStatusHolding,
} from "../../features/agents/status/apolloHolding";
import type { RunRecord } from "../../features/agents/status/types";
import { readBoardRows, writeBoardRows, type BoardRows } from "./board/boardQueries";

/** Bump the version when the shape of the rows changes; an old one is then dropped. */
const VERSION = 2;
const storageKey = (macId: string, version = VERSION) =>
  `ticketry.phone.board:v${version}:${macId}`;

interface SavedBoard {
  readonly projectId: string;
  /** When the phone last knew this to be true; RFC 3339. */
  readonly liveAt: string;
  readonly rows: BoardRows;
  readonly runs: readonly RunRecord[];
}

export type RestoredBoard = Pick<SavedBoard, "projectId" | "liveAt">;

function readSaved(macId: string): SavedBoard | null {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey(macId)) ?? "null") as SavedBoard | null;
    return typeof saved?.projectId === "string" && typeof saved.liveAt === "string"
      && Array.isArray(saved.runs) && saved.rows
      ? saved
      : null;
  } catch {
    return null;
  }
}

/** Keep the board now on screen. A full or blocked store keeps the one before. */
export function saveBoard(macId: string, projectId: string): void {
  try {
    const rows = readBoardRows(projectId);
    if (!rows) return;
    const saved: SavedBoard = {
      projectId,
      liveAt: new Date().toISOString(),
      rows,
      runs: Object.values(readAgentStatusHolding().runs).filter((run) => run.state !== "exited"),
    };
    localStorage.setItem(storageKey(macId), JSON.stringify(saved));
  } catch {
    // Nothing depends on it: the phone only opens to an empty screen next time.
  }
}

/** Put the saved board back in the cache, as it was. Null when there is none to use. */
export function restoreBoard(macId: string): RestoredBoard | null {
  remove(storageKey(macId, VERSION - 1));
  const saved = readSaved(macId);
  if (!saved) return null;
  try {
    writeBoardRows(saved.projectId, saved.rows);
    if (!readBoardRows(saved.projectId)) throw new Error("The saved board is incomplete.");
    replaceAgentStatusHolding({
      projectId: saved.projectId,
      complete: false,
      runs: Object.fromEntries(saved.runs.map((run) => [run.agent_run_id, run])),
      automationAttempts: {},
      automationByTask: {},
      stallEpoch: 0,
    });
    return { projectId: saved.projectId, liveAt: saved.liveAt };
  } catch {
    // Written by another version, or damaged.
    forgetBoard(macId);
    return null;
  }
}

export function forgetBoard(macId: string): void {
  remove(storageKey(macId));
}

function remove(key: string): void {
  try {
    localStorage.removeItem(key);
  } catch {
    // It was never stored.
  }
}
