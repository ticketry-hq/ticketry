import { StateRulesSheet } from "./StateRulesSheet";
import type { WorkflowPanel } from "./workflowPanels";
import "./workflow.css";

export default function WorkflowPanelHost({ panel }: { panel: WorkflowPanel }) {
  return <StateRulesSheet stateId={panel.stateId} moduleId={panel.moduleId} />;
}
