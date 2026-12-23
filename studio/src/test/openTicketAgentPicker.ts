import { act } from "@testing-library/react";
import { useModalStore } from "../app/modal/modalStore";
import { ticketAgentPicker } from "../features/studio/modals/PlanFeature";

/** Open the agent picker for a ticket, as the `o` shortcut does. */
export function openTicketAgentPicker(context: {
  projectId: string;
  moduleId: string;
  taskId: string;
}): void {
  const { projectId, moduleId, taskId } = context;
  act(() => useModalStore.getState().pushModal({
    type: "agent-picker",
    payload: ticketAgentPicker({ projectId, moduleId, taskId }),
  }));
}
