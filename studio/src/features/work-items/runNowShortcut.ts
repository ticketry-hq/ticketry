import { compactWorktrackerId, publicWorktrackerId } from "../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../shared/apollo/client";
import { useClientStore } from "../../state/clientStore";
import { WorkTrackerModuleOpenDocument } from "./generated/workItems.documents";
import { workItemFromIssue } from "./issueAdapter";
import { getWorkItemSnapshot } from "./queries";
import { startRunNow } from "./runNow";

const commands = new Map<string, () => void>();

/**
 * The visible Run now action registers its own launch, so the shortcut takes
 * the same steps as the button (the board Module folder step included).
 */
export function registerRunNowCommand(issueId: string, command: () => void): () => void {
  commands.set(issueId, command);
  return () => {
    if (commands.get(issueId) === command) commands.delete(issueId);
  };
}

export function startRunNowForSelectedItem(): boolean {
  const ui = useClientStore.getState();
  const command = ui.selectedTaskId ? commands.get(ui.selectedTaskId) : undefined;
  if (command) {
    command();
    return true;
  }
  const opened = ui.selectedModuleId
    ? studioApolloClient().readQuery({
        query: WorkTrackerModuleOpenDocument,
        variables: { moduleId: compactWorktrackerId(ui.selectedModuleId) },
        optimistic: true,
        returnPartialData: true,
      })
    : undefined;
  const row = opened?.work_items?.nodes.find(
    (candidate) => publicWorktrackerId(candidate.id) === ui.selectedTaskId,
  );
  const item = row
    ? workItemFromIssue(row)
    : getWorkItemSnapshot(ui.selectedTaskId);
  // Without a visible Run now action the ordinary launch explains its own folder gate.
  return item ? startRunNow(item, ui.selectedModuleId) : false;
}
