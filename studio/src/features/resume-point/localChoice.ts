// This Mac's navigation choice that the shared Resume point may not hold yet.
// A reload, quit or failed write can drop the debounced save, so the choice is
// recorded the moment it is made and survives the page. The last observed
// receipt lets the next page tell whether the shared point has changed.
const LOCAL_CHOICE_KEY = "studio.resumePoint.localChoice:v1";
const OBSERVED_KEY = "studio.resumePoint.observed:v1";
const MAX_SENT = 8;

export interface StoredResumePointRow {
  scope: string;
  updated_at: string;
  value: unknown;
}

interface LocalChoice {
  /** Local sequence used to match save acknowledgements to navigation changes. */
  at: number;
  /** The stored point this Mac knew when the unsaved choice began. */
  base: string | null;
  /** Digests of the points this Mac sent since then; any of them may still land. */
  sent: string[];
  projectId: string;
  moduleId: string | null;
}

export function receipt(row: StoredResumePointRow): string {
  return JSON.stringify([row.scope, row.updated_at, serializeResumePointValue(row.value)]);
}

export function serializeResumePointValue(value: unknown): string {
  return JSON.stringify(value, (_key, item: unknown) => item && typeof item === "object" && !Array.isArray(item)
    ? Object.fromEntries(Object.entries(item as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
    : item);
}

/** Small stable digest so the record stays tiny however large a point is. */
function digest(value: unknown): string {
  const text = serializeResumePointValue(value);
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index);
    h1 = Math.imul(h1 ^ code, 2654435761);
    h2 = Math.imul(h2 ^ code, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return `${(h2 >>> 0).toString(36)}${(h1 >>> 0).toString(36)}`;
}

function read<T>(key: string): T | null {
  try {
    const raw = localStorage.getItem(key);
    return raw === null ? null : JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

function write(key: string, value: unknown): void {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* unavailable storage falls back to the stored point */
  }
}

export function readLocalChoice(): LocalChoice | null {
  const choice = read<LocalChoice>(LOCAL_CHOICE_KEY);
  if (!choice || typeof choice.at !== "number" || typeof choice.projectId !== "string" ||
      !Array.isArray(choice.sent)) return null;
  return choice;
}

export function observedReceipt(): string | null {
  const value = read<unknown>(OBSERVED_KEY);
  return typeof value === "string" ? value : null;
}

/** Remember the stored point this Mac now matches; any unsaved choice is settled. */
export function settleLocalChoice(row: StoredResumePointRow): void {
  write(OBSERVED_KEY, receipt(row));
  write(LOCAL_CHOICE_KEY, null);
}

/** Record a navigation change before its debounced save can be lost. */
export function recordLocalChoice(projectId: string, moduleId: string | null): number {
  const prior = readLocalChoice();
  const at = Math.max(Date.now(), (prior?.at ?? 0) + 1);
  write(LOCAL_CHOICE_KEY, {
    at, projectId, moduleId,
    base: prior ? prior.base : observedReceipt(),
    sent: prior?.sent ?? [],
  } satisfies LocalChoice);
  return at;
}

/** Note a point this Mac is about to write; it may land after a reload. */
export function noteSentPoint(value: unknown): void {
  const choice = readLocalChoice();
  if (!choice) return;
  write(LOCAL_CHOICE_KEY, { ...choice, sent: [...choice.sent, digest(value)].slice(-MAX_SENT) });
}

/**
 * A write succeeded. If no newer choice followed the one it carried, this Mac
 * and the stored point agree again; otherwise the row is this Mac's own.
 */
export function confirmWrite(row: StoredResumePointRow, choiceAt: number | null): void {
  const choice = readLocalChoice();
  if (!choice || choiceAt === null || choice.at <= choiceAt) {
    settleLocalChoice(row);
    return;
  }
  write(OBSERVED_KEY, receipt(row));
  write(LOCAL_CHOICE_KEY, { ...choice, base: receipt(row) });
}

/** Nothing was left to save: the last written point already matches this Mac. */
export function clearLocalChoice(choiceAt: number | null): void {
  const choice = readLocalChoice();
  if (choice && choiceAt !== null && choice.at <= choiceAt) write(LOCAL_CHOICE_KEY, null);
}

/** Keep the pending choice over a shared point this Mac already saw or sent. */
export function pendingChoiceFor(row: StoredResumePointRow): LocalChoice | null {
  const choice = readLocalChoice();
  if (!choice) return null;
  // An unfamiliar row is the board's current choice. Its timestamp and the
  // local sequence come from independent clocks and cannot order the choices.
  if (receipt(row) === choice.base || choice.sent.includes(digest(row.value))) return choice;
  return null;
}
