import type { ComponentType, ReactNode } from "react";

import type { DemoMac } from "../../demo/demoMac";
import { PadDataProvider, type PadData } from "../data/padData";
import { demoChangesData } from "./changes/demoChangesData";
import { demoDocumentsData } from "./documents/demoDocumentsData";
import { demoTicketData } from "./ticket/demoTicketData";
import { demoWorkflowData } from "./workflow/demoWorkflowData";

/** The iPad's data from a {@link DemoMac}. */
export function demoPadData(mac: DemoMac): ComponentType<{ children: ReactNode }> {
  const value: PadData = {
    ticket: demoTicketData(mac),
    documents: demoDocumentsData(mac),
    changes: demoChangesData(mac),
    workflow: demoWorkflowData(mac),
  };
  return function DemoPadData({ children }) {
    return <PadDataProvider value={value}>{children}</PadDataProvider>;
  };
}
