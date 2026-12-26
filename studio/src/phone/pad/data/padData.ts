/**
 * What only the layouts with a left column know and do, beside `phoneData`.
 *
 * Each part of the iPad app has its own contract in a folder next to this
 * file. The page loads all of it when such a layout is first drawn, so an
 * iPhone never does. As with `phoneData`, the screens read these contracts and
 * nothing below them.
 */
import { createContext, useContext } from "react";

import type { ChangesData } from "./changes/changesData";
import type { DocumentsData } from "./documents/documentsData";
import type { TicketData } from "./ticket/ticketData";
import type { WorkflowData } from "./workflow/workflowData";

/** The same object for as long as the Mac is: what changes comes from the hooks in it. */
export interface PadData {
  readonly ticket: TicketData;
  readonly documents: DocumentsData;
  readonly changes: ChangesData;
  readonly workflow: WorkflowData;
}

const PadDataContext = createContext<PadData | null>(null);

export const PadDataProvider = PadDataContext.Provider;

export function usePadData(): PadData {
  const data = useContext(PadDataContext);
  if (!data) throw new Error("PadDataProvider is missing.");
  return data;
}
