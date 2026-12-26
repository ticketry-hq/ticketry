import { AskSheet } from "./AskSheet";
import type { ChangesPanel } from "./changesPanels";
import { CheckoutsSheet } from "./CheckoutsSheet";
import { DiscardSheet } from "./DiscardSheet";
import { MergeSheet } from "./MergeSheet";

export default function ChangesPanelHost({ panel }: { panel: ChangesPanel }) {
  switch (panel.name) {
    case "ask": return <AskSheet request={panel.request} about={panel.about} />;
    case "discard": return <DiscardSheet moduleId={panel.moduleId} ticketId={panel.ticketId} />;
    case "merge": return <MergeSheet moduleId={panel.moduleId} ticketId={panel.ticketId} />;
    case "checkouts": return <CheckoutsSheet moduleId={panel.moduleId} ticketId={panel.ticketId} />;
  }
}
