import type { ChangesPanel } from "./changes/changesPanels";
import type { DocumentsPanel } from "./documents/documentsPanels";
import type { TicketPanel } from "./ticket/ticketPanels";
import type { WorkflowPanel } from "./workflow/workflowPanels";

/** The sheets that only the layouts with a left column open. `PadPanelHost` draws them. */
export type PadPanel =
  /** Every module of the Mac: open on this iPad, or closed. */
  | { readonly part: "shell"; readonly name: "modules" }
  | TicketPanel
  | DocumentsPanel
  | ChangesPanel
  | WorkflowPanel;
