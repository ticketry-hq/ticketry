import { createApolloStore } from "../../shared/apollo/localState";
import { readPanelLayout, readExpandedIdsByModule, rememberTaskSelection } from "../../state/persistence";
import type { ClientState, TicketWorkspaceViewState } from "./types";
import { moduleSelectionActions } from "./moduleSelection";
import { workspaceTabActions } from "./workspaceTabs";
import { navigationActions } from "./navigation";
import { initialCollapsedStateIds, rowExpansionActions } from "./rowExpansion";
import { taskSelectionActions } from "./taskSelection";
import { statusCursorActions } from "./statusCursor";
import { shellCompatibility } from "./shellCompatibility";

export type {
  FocusedPane,
  EditViewZone,
  NavigationModality,
  SelectionSurface,
  ClientState,
  TicketWorkspaceViewState,
  WorkspaceSelection,
  SetWorkspaceState,
  GetWorkspaceState,
} from "./types";
export { DEFAULT_WORKSPACE } from "./workspaceTabs";
export { editViewZoneOrder, isEngageableZone, visiblePaneOrder, resolveCursorId } from "./navigation";

export const useClientStore = createApolloStore<ClientState>("client", (set, get) => ({
  selectedModuleId: null,
  selectedTaskId: null,
  workspaceSelection: { kind: "task" },
  workspaces: {},
  activeByTask: {},
  focusedPane: "tasks",
  editViewZone: "stories",
  editViewBodyEngaged: false,
  navigationModality: "keyboard",
  modulesCursorId: null,
  sidebarVisible: false,
  panelLayout: readPanelLayout(),
  expandedIdsByModule: readExpandedIdsByModule(),
  collapsedStateIds: initialCollapsedStateIds,
  selection: { surface: null, ids: new Set(), anchorId: null },
  storySearchQuery: "",
  workItemCursorsByProject: {},

  ...moduleSelectionActions(set, get),
  ...workspaceTabActions(set, get),
  requestResumeRestoration(bucket) {
    set((state) => {
      const previous: TicketWorkspaceViewState = state.workspaces[bucket] ??
        { active: "details", activeDocId: null, closedDocIds: [] };
      return { workspaces: {
        ...state.workspaces,
        [bucket]: { ...previous, resumeRevision: (previous.resumeRevision ?? 0) + 1 },
      } };
    });
  },
  ...navigationActions(set, get),
  ...rowExpansionActions(set, get),
  ...taskSelectionActions(set, get),
  ...statusCursorActions(set, get),
} as ClientState), shellCompatibility);

useClientStore.subscribe((state, previous) => {
  if (
    !state.selectedModuleId ||
    !state.selectedTaskId ||
    (state.selectedModuleId === previous.selectedModuleId &&
      state.selectedTaskId === previous.selectedTaskId)
  ) {
    return;
  }
  rememberTaskSelection(state.selectedModuleId, state.selectedTaskId);
});

// Compatibility exports while feature callers move to their shell-owned stores.
export { dialog } from "../../app/shell/dialogStore";
export { toast, type ToastAction } from "../../app/shell/toastStore";
