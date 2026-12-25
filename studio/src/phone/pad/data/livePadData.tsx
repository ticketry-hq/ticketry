import type { ComponentType, ReactNode } from "react";

import type { PhoneSession } from "../../data/phoneSession";
import type { PhoneLink } from "../../link/phoneLink";
import { liveChangesData } from "./changes/liveChangesData";
import { liveDocumentsData } from "./documents/liveDocumentsData";
import { PadDataProvider, type PadData } from "./padData";
import { liveTicketData } from "./ticket/liveTicketData";
import { liveWorkflowData } from "./workflow/liveWorkflowData";

export interface LivePadOptions {
  readonly link: PhoneLink;
  readonly session: PhoneSession;
}

/** The iPad's data from one paired Mac. */
export function livePadData(options: LivePadOptions): ComponentType<{ children: ReactNode }> {
  const value: PadData = {
    ticket: liveTicketData(options),
    documents: liveDocumentsData(options),
    changes: liveChangesData(options),
    workflow: liveWorkflowData(),
  };
  return function LivePadData({ children }) {
    return <PadDataProvider value={value}>{children}</PadDataProvider>;
  };
}
