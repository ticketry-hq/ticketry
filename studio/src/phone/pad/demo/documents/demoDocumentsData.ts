import { useSyncExternalStore } from "react";

import { notConnectedMessage } from "../../../data/actions/refusalMessages";
import type { ActionFailure, Loaded } from "../../../data/phoneData";
import type { DemoMac } from "../../../demo/demoMac";
import { demoId } from "../../../demo/demoTickets";
import type { DocumentsData, FileText, PadAttachment, PadDocument } from "../../data/documents/documentsData";
import { CHANGED_SPEC, demoAttachments, demoFiles, type DemoFile } from "./demoDocuments";

interface DemoFolder {
  readonly documents: readonly DemoFile<PadDocument>[];
  readonly attachments: readonly DemoFile<PadAttachment>[];
}

const NOTHING: Loaded<readonly never[]> = { status: "ready", value: [] };
const OFFLINE = { status: "failed", message: "Your Mac is offline." } as const;

/**
 * One ticket with a design folder. `changed`: someone at the Mac saves the file
 * first. `refused`: the Mac cannot write it. `unread`: nothing was opened before
 * the Mac went away. `unreadable`: the Mac cannot read the folder.
 */
export function demoDocumentsData(mac: DemoMac): DocumentsData {
  let folder: DemoFolder = { documents: demoFiles(), attachments: demoAttachments() };
  const listeners = new Set<() => void>();
  const change = (next: Partial<DemoFolder>) => {
    folder = { ...folder, ...next };
    listeners.forEach((listener) => listener());
  };
  const useFolder = () => useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  }, () => folder);
  const write = (id: string, { text, version }: FileText) => change({
    documents: folder.documents.map((one) =>
      one.shown.id === id ? { text, shown: { ...one.shown, version } } : one),
  });
  const answer = async <T,>(act: () => T): Promise<T | ActionFailure> => {
    await new Promise((resolve) => setTimeout(resolve, mac.pace.answer));
    const message = notConnectedMessage(mac.read().connection);
    return message ? { ok: false, message } : act();
  };

  const documentLists = keepLast<readonly PadDocument[]>();
  const attachmentLists = keepLast<readonly PadAttachment[]>();
  const texts = new WeakMap<DemoFile<unknown>, Loaded<FileText>>();
  const hasFolder = (ticketId: string) => ticketId === demoId(915);

  return {
    useDocuments({ id }) {
      const { documents } = useFolder();
      if (!hasFolder(id)) return NOTHING;
      if (mac.situation.documents === "unreadable") {
        return { status: "failed", message: "Your Mac could not read its folder." };
      }
      return documentLists(documents, () => documents.map(({ shown }) => shown));
    },
    useAttachments(ticketId) {
      const { attachments } = useFolder();
      return hasFolder(ticketId) ? attachmentLists(attachments, () => attachments.map(({ shown }) => shown)) : NOTHING;
    },
    useText({ id }) {
      const { documents, attachments } = useFolder();
      const file = [...documents, ...attachments].find(({ shown }) => shown.id === id);
      if (mac.situation.documents === "unread") return OFFLINE;
      if (!file) return { status: "failed", message: "It is no longer on your Mac." };
      const known = texts.get(file)
        ?? { status: "ready", value: { text: file.text, version: file.shown.version } } as const;
      texts.set(file, known);
      return known;
    },
    saveDocument: ({ file, text, version }) => answer(() => {
      if (mac.situation.documents === "refused") {
        return { ok: false, message: "Your Mac could not write the file. Your words are kept here." };
      }
      if (mac.situation.documents === "changed") {
        mac.situation.documents = undefined;
        write(file.id, CHANGED_SPEC);
      }
      const current = folder.documents.find(({ shown }) => shown.id === file.id);
      if (!current) return { ok: false, message: "This file is no longer on your Mac. Your words are kept here." };
      if (current.shown.version !== version) {
        return { ok: false, changed: { text: current.text, version: current.shown.version } };
      }
      const saved = `${version}+`;
      write(file.id, { text, version: saved });
      return { ok: true, version: saved };
    }),
    removeAttachment: ({ attachmentId }) => answer(() => {
      change({ attachments: folder.attachments.filter(({ shown }) => shown.id !== attachmentId) });
      return { ok: true, value: undefined };
    }),
  };
}

/** The same answer for as long as what it is made of is the same. */
function keepLast<T>() {
  let last: { from: unknown; loaded: Loaded<T> } = { from: null, loaded: { status: "loading" } };
  return (from: unknown, make: () => T): Loaded<T> => {
    if (last.from !== from) last = { from, loaded: { status: "ready", value: make() } };
    return last.loaded;
  };
}
