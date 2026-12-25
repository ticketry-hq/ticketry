/**
 * What this iPad remembers for itself, per paired Mac: which modules are open
 * here, what each one showed last, and which states are folded. The Mac keeps
 * its own hidden tabs and never hears of these. Only the layouts with a left
 * column write it, so an iPhone never has one.
 */
import { useMemo, useSyncExternalStore } from "react";

import type { PhoneBoard, PhoneModule } from "../data/phoneData";
import type { Place } from "./navigationStack";

export interface PadRecord {
  /** Module ids, in no order. Null until a wide window first opened: then the Mac's own tabs count. */
  readonly open: readonly string[] | null;
  readonly lastModule: string | null;
  /** By module id: what its work area showed last. */
  readonly places: Readonly<Record<string, Place>>;
  /** By module id, then by state id or `conversations`. Only what the person changed is in it. */
  readonly folded: Readonly<Record<string, Readonly<Record<string, boolean>>>>;
  readonly columnHidden: boolean;
}

const EMPTY: PadRecord = { open: null, lastModule: null, places: {}, folded: {}, columnHidden: false };
const storageKey = (macId: string) => `ticketry.phone.ipad:v1:${macId}`;

const isRecord = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && !Array.isArray(value);
const text = (value: unknown): value is string => typeof value === "string" && value !== "";

/** Null for anything that is not a place inside a module. */
function savedPlace(value: unknown): Place | null {
  if (!isRecord(value)) return null;
  const { screen, ticketId, runId, moduleId, documentId, file } = value;
  switch (screen) {
    case "ticket":
      return text(ticketId) ? { screen, ticketId, ...(text(documentId) && { documentId }) } : null;
    case "agent":
      return text(ticketId) ? { screen, ticketId, ...(text(runId) && { runId }) } : null;
    case "conversation":
      return text(runId) ? { screen, runId } : null;
    case "changes":
      return text(moduleId)
        ? { screen, moduleId, ticketId: text(ticketId) ? ticketId : null, ...(text(file) && { file }) }
        : null;
    default: return null;
  }
}

function entries<T>(value: unknown, read: (one: unknown) => T | null): Record<string, T> {
  if (!isRecord(value)) return {};
  return Object.fromEntries(Object.entries(value).flatMap(([key, one]) => {
    const kept = read(one);
    return kept === null ? [] : [[key, kept] as const];
  }));
}

const flag = (value: unknown) => (typeof value === "boolean" ? value : null);

function load(macId: string): PadRecord {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey(macId)) ?? "null");
    if (!isRecord(saved)) return EMPTY;
    return {
      open: Array.isArray(saved.open) ? saved.open.filter(text) : null,
      lastModule: text(saved.lastModule) ? saved.lastModule : null,
      places: entries(saved.places, savedPlace),
      folded: entries(saved.folded, (one) => entries(one, flag)),
      columnHidden: saved.columnHidden === true,
    };
  } catch {
    return EMPTY;
  }
}

export interface PadRecordStore {
  read(): PadRecord;
  update(change: (current: PadRecord) => Partial<PadRecord>): void;
  subscribe(listener: () => void): () => void;
}

export function createPadRecord(macId: string): PadRecordStore {
  let current = load(macId);
  const listeners = new Set<() => void>();
  return {
    read: () => current,
    update(change) {
      current = { ...current, ...change(current) };
      try {
        localStorage.setItem(storageKey(macId), JSON.stringify(current));
      } catch {
        // It then lasts as long as the page.
      }
      listeners.forEach((listener) => listener());
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

export function forgetPadRecord(macId: string): void {
  try {
    localStorage.removeItem(storageKey(macId));
  } catch {
    // Nothing was stored.
  }
}

/** The record of this Mac for as long as its board is on screen. */
export function usePadRecord(macId: string): readonly [PadRecord, PadRecordStore] {
  const store = useMemo(() => createPadRecord(macId), [macId]);
  return [useSyncExternalStore(store.subscribe, store.read), store];
}

/** The modules open on this iPad in the Mac's order; before there is a record, the Mac's own tabs. */
export function openModules(board: PhoneBoard, record: PadRecord): readonly PhoneModule[] {
  if (!record.open) return board.modules;
  const open = new Set(record.open);
  return board.allModules.filter(({ id }) => open.has(id));
}

/** Opens or closes one module here, starting from the Mac's tabs the first time. */
export function withModule(board: PhoneBoard, record: PadRecord, moduleId: string, isOpen: boolean): Partial<PadRecord> {
  const others = (record.open ?? board.modules.map(({ id }) => id)).filter((id) => id !== moduleId);
  return { open: isOpen ? [...others, moduleId] : others };
}
