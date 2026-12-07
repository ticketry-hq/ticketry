/** App startup routes actions through the feature's narrow navigation entry. */
export {
  routeTaskWorkspaceEditViewAction,
  routeTaskWorkspaceTabAction,
  routeTaskWorkspaceTabChord,
  closeTerminalTab,
} from "../../../../features/task-workspace/navigation";
export { useClientStore as useTicketWorkspaceStore } from "../../../../state/clientStore";
