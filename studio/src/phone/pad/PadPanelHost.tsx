import { lazy, Suspense } from "react";

import type { PadPanel } from "./padPanel";
import { ModulesPanel } from "./shell/ModulesPanel";
import { PanelContext } from "./usePanelState";

const TicketPanelHost = lazy(() => import("./ticket/TicketPanelHost"));
const DocumentsPanelHost = lazy(() => import("./documents/DocumentsPanelHost"));
const ChangesPanelHost = lazy(() => import("./changes/ChangesPanelHost"));
const WorkflowPanelHost = lazy(() => import("./workflow/WorkflowPanelHost"));

/** Draws the one open sheet that belongs to the wide layouts. */
export function PadPanelHost({ panel }: { panel: PadPanel }) {
  return (
    <PanelContext.Provider value={panel}>
      <Suspense fallback={null}>{sheet(panel)}</Suspense>
    </PanelContext.Provider>
  );
}

function sheet(panel: PadPanel) {
  switch (panel.part) {
    case "shell": return <ModulesPanel />;
    case "ticket": return <TicketPanelHost panel={panel} />;
    case "documents": return <DocumentsPanelHost panel={panel} />;
    case "changes": return <ChangesPanelHost panel={panel} />;
    case "workflow": return <WorkflowPanelHost panel={panel} />;
  }
}
