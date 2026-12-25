import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { refreshRead } from "../../../shared/apollo/declaredMutation";
import { WorkTrackerProjectOpenDocument } from "../../projects/generated/projects.documents";

/**
 * The workflow catalog: every state, issue type and per-type workflow setting.
 * A leaf of its own, so the phone page can use the policy writes without the
 * desktop's screens.
 */
export const workflowCatalog = (projectId: string) =>
  refreshRead(WorkTrackerProjectOpenDocument, { projectId: compactWorktrackerId(projectId) });
