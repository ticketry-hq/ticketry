import { useQuery } from "@apollo/client/react";
import { useEffect, useMemo, useSyncExternalStore } from "react";

import { listTaskDocuments } from "../../../../features/documents/documentRegistry";
import {
  TaskDocumentRegistryDocument,
  type TaskDocumentRegistryQuery,
} from "../../../../features/documents/generated/documentRegistry.documents";
import { studioApolloClient } from "../../../../shared/apollo/client";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import { createReload, type Reload } from "../../../data/live/reload";
import type { Loaded, PhoneTicket } from "../../../data/phoneData";
import { usePhoneSession } from "../../../data/phoneSession";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";
import type { PhoneLink } from "../../../link/phoneLink";
import { documentNames } from "./documentNames";
import type { DocumentsData, PadDocument } from "./documentsData";

type Ticket = Pick<PhoneTicket, "id" | "moduleId">;

interface Followed {
  users: number;
  readonly reload: Reload;
  readonly stop: () => void;
}

/** The Mac looks through the folder and answers with what is in it now. */
async function readRegistry({ id, moduleId }: Ticket): Promise<void> {
  const { projectId } = usePhoneSession.getState();
  const documents = await listTaskDocuments(id, projectId ?? undefined, moduleId ?? undefined);
  studioApolloClient().writeQuery<TaskDocumentRegistryQuery>({
    query: TaskDocumentRegistryDocument,
    variables: { taskId: id },
    data: {
      document_registry: {
        __typename: "DesignDocumentsConnection",
        nodes: documents.map((one) => ({
          __typename: "DesignDocuments",
          id: one.id,
          relPath: one.rel_path,
          contentDigest: one.content_digest ?? null,
        })),
      },
    } as unknown as TaskDocumentRegistryQuery,
  });
}

/**
 * The documents of the tickets on screen. The tabs, Details and the open
 * document all show the same list, so they share one read of it.
 */
export function followTicketDocuments(link: PhoneLink, fileChanges: ChangeSignal): DocumentsData["useDocuments"] {
  const followed = new Map<string, Followed>();
  const failures = new Map<string, string>();
  const listeners = new Set<() => void>();
  const setFailure = (ticketId: string, message: string | null) => {
    if (message) failures.set(ticketId, message);
    else failures.delete(ticketId);
    listeners.forEach((listener) => listener());
  };
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };

  const follow = (ticket: Ticket): (() => void) => {
    let one = followed.get(ticket.id);
    if (!one) {
      const reload = createReload(async () => {
        try {
          await readRegistry(ticket);
          setFailure(ticket.id, null);
        } catch (error) {
          setFailure(ticket.id, phoneLinkFailure(error)?.code === "unreachable"
            ? "Your Mac did not answer."
            : "Your Mac could not read its folder.");
          throw error;
        }
      });
      one = { users: 0, reload, stop: fileChanges.on(ticket.id, reload.request) };
      followed.set(ticket.id, one);
      void reload.now().catch(() => {});
    }
    one.users += 1;
    const mine = one;
    return () => {
      mine.users -= 1;
      if (mine.users > 0) return;
      mine.stop();
      mine.reload.cancel();
      followed.delete(ticket.id);
    };
  };

  return function useDocuments({ id, moduleId }): Loaded<readonly PadDocument[]> {
    const { connection: { state } } = usePhoneSession();
    const live = state === "live";
    useEffect(() => (live ? follow({ id, moduleId }) : undefined), [live, id, moduleId]);

    const failure = useSyncExternalStore(subscribe, () => failures.get(id));
    const { data } = useQuery(TaskDocumentRegistryDocument, {
      client: studioApolloClient(),
      variables: { taskId: id },
      fetchPolicy: "cache-only",
    });
    const rows = (data as TaskDocumentRegistryQuery | undefined)?.document_registry?.nodes;
    return useMemo(() => {
      if (rows) {
        const names = documentNames(rows.map(({ relPath }) => relPath));
        return {
          status: "ready",
          value: rows.map(({ id: documentId, relPath, contentDigest }, at) => ({
            id: documentId,
            kind: /\.md$/i.test(relPath) ? "markdown" : "html",
            path: relPath,
            label: names[at]!,
            version: contentDigest,
            address: link.documentUrl(documentId, relPath),
          })),
        };
      }
      if (failure) return { status: "failed", message: failure };
      return state === "offline" ? { status: "failed", message: "Your Mac is offline." } : { status: "loading" };
    }, [rows, failure, state]);
  };
}
