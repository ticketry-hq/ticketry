import { useEffect, useMemo, useSyncExternalStore } from "react";

import type { ChangeSignal } from "../../../data/live/changeSignal";
import type { Loaded } from "../../../data/phoneData";
import { usePhoneSession } from "../../../data/phoneSession";
import type { FileText, PadFile } from "./documentsData";

/** Going back to one of these shows it at once, and where it was. */
const KEPT = 8;

export class FileReadError extends Error {
  constructor(message: string, readonly gone = false) {
    super(message);
  }
}

/** One file as the Mac has it now. Throws a {@link FileReadError} to show as it is. */
export async function readFileText(address: string): Promise<FileText> {
  let response: Response;
  try {
    response = await fetch(address, { cache: "no-store" });
  } catch {
    throw new FileReadError("Your Mac did not answer.");
  }
  if (response.status === 404) throw new FileReadError("It is no longer on your Mac.", true);
  if (!response.ok) {
    throw new FileReadError(response.status >= 500 ? "Your Mac did not answer." : "Your Mac could not read it.");
  }
  const etag = response.headers.get("etag") ?? "";
  return {
    text: await response.text().catch(() => { throw new FileReadError("Your Mac did not answer."); }),
    version: etag.replace(/^W\//, "").replace(/^"|"$/g, "") || null,
  };
}

interface Kept {
  /** The version the list named when this was read; the content may be newer. */
  readonly askedFor: string | null;
  readonly text: FileText | null;
  readonly failure: string | null;
}

export interface FileTexts {
  useText(file: PadFile): Loaded<FileText>;
  /** These are the Mac's words now: it just saved or sent them. */
  put(address: string, text: FileText): void;
}

/** The files read last, for as long as the page lives: nothing of them is stored. */
export function createFileTexts(fileChanges: ChangeSignal): FileTexts {
  const kept = new Map<string, Kept>();
  const reading = new Set<string>();
  const listeners = new Set<() => void>();
  const keep = (address: string, next: Kept) => {
    kept.delete(address);
    kept.set(address, next);
    for (const oldest of kept.keys()) {
      if (kept.size <= KEPT) break;
      kept.delete(oldest);
    }
    listeners.forEach((listener) => listener());
  };
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };

  const load = async (address: string, version: string | null): Promise<void> => {
    const reads = `${address} ${version}`;
    if (reading.has(reads)) return;
    reading.add(reads);
    try {
      const text = await readFileText(address);
      keep(address, { askedFor: version, text: { ...text, version: text.version ?? version }, failure: null });
    } catch (error) {
      const message = error instanceof FileReadError ? error.message : "Your Mac could not read it.";
      keep(address, { askedFor: version, text: kept.get(address)?.text ?? null, failure: message });
    } finally {
      reading.delete(reads);
    }
  };
  const isCurrent = (address: string, version: string | null) => {
    const one = kept.get(address);
    return !!one && !one.failure && (one.askedFor === version || one.text?.version === version);
  };

  return {
    put: (address, text) => keep(address, { askedFor: text.version, text, failure: null }),
    useText({ id, address, version }) {
      const { connection: { state } } = usePhoneSession();
      const live = state === "live";
      useEffect(() => {
        if (!live) return;
        const read = () => {
          if (!isCurrent(address, version)) void load(address, version);
        };
        read();
        return fileChanges.on(id, read);
      }, [live, id, address, version]);

      const one = useSyncExternalStore(subscribe, () => kept.get(address));
      return useMemo(() => {
        if (one?.text) return { status: "ready", value: one.text };
        if (state === "offline") return { status: "failed", message: "Your Mac is offline." };
        return one?.failure ? { status: "failed", message: one.failure } : { status: "loading" };
      }, [one, state]);
    },
  };
}
