import { createApolloStore } from "../../shared/apollo/localState";
import * as api from "../workflows";
import { ApiError } from "../../shared/api/errors";
import { mutationFailurePhase } from "../../shared/apollo/declaredMutation";
import { toast } from "../../state/clientStore";
import {
  getStatesSnapshot,
  removeState,
  setStates,
  setStatesSorted,
  upsertState,
} from "../../features/projects";
import {
  ensureSettings as ensureSettingsData,
  getIssueTypesSnapshot,
  loadSettings as loadSettingsData,
  refreshSubtreeRunCapabilities as refreshCapabilitiesData,
  setIssueTypes,
  setIssueTypesSorted,
  synchronizeSubtreeRunCapabilities as synchronizeCapabilities,
} from "./queries";
import type {
  IssueType,
  IssueTypeCreate,
  IssueTypePatch,
  State,
  StateCreate,
  StatePatch,
} from "../../shared/api/types";

function errMessage(e: unknown): string {
  if (e instanceof ApiError) return `${e.status}: ${e.message}`;
  return e instanceof Error ? e.message : String(e);
}

// Client state only: which project the settings surface is showing, and the
// last mutation error. Issue types, workflow states, and the subtree-run
// capability map live in the query cache (./queries, features/projects).
interface SettingsState {
  projectId: string | null;
  /** Mutation-error message — no longer rendered inline; mutations toast (#638). */
  error: string | null;
  /** Page-LOAD error: set only by loadSettings; SettingsView renders THIS inline. */
  loadError: string | null;

  /** Always refetches. Use for an explicit reload (project switch, page load). */
  loadSettings: (projectId: string) => Promise<void>;
  /** Loads at most once per project, sharing one request across N callers. */
  ensureSettings: (projectId: string) => Promise<void>;
  refreshSubtreeRunCapabilities: (projectId: string) => Promise<void>;
  synchronizeSubtreeRunCapabilities: (
    projectId: string,
    issueTypeId: string,
    enabledStateIds: string[],
  ) => void;

  // Issue types (G1)
  createType: (body: IssueTypeCreate) => Promise<IssueType | null>;
  patchType: (id: string, patch: IssueTypePatch) => Promise<void>;
  deleteType: (id: string, reassignTo?: string) => Promise<void>;
  reorderTypes: (orderedIds: string[]) => Promise<void>;

  // Workflow states (G2)
  createState: (body: StateCreate) => Promise<State | null>;
  patchState: (id: string, patch: StatePatch) => Promise<void>;
  deleteState: (id: string, reassignTo?: string) => Promise<void>;
  reorderStates: (orderedIds: string[]) => Promise<void>;
}

export const useSettingsStore = createApolloStore<SettingsState>("settings", (set, get) => ({
  projectId: null,
  error: null,
  loadError: null,

  async ensureSettings(projectId) {
    set({ projectId });
    try {
      await ensureSettingsData(projectId);
    } catch (e) {
      if (get().projectId === projectId) set({ loadError: errMessage(e) });
    }
  },

  async loadSettings(projectId) {
    set({ projectId, loadError: null });
    try {
      await loadSettingsData(projectId);
    } catch (e) {
      if (get().projectId === projectId) set({ loadError: errMessage(e) });
    }
  },

  async refreshSubtreeRunCapabilities(projectId) {
    await refreshCapabilitiesData(projectId);
  },

  synchronizeSubtreeRunCapabilities(projectId, issueTypeId, enabledStateIds) {
    synchronizeCapabilities(projectId, issueTypeId, enabledStateIds);
  },

  // --- issue types ----------------------------------------------------------

  async createType(body) {
    const projectId = get().projectId;
    if (!projectId) return null;
    try {
      // The declared mutation refreshes the catalog before resolving.
      return await api.createIssueType(projectId, body);
    } catch (e) {
      toast.error(errMessage(e));
      set({ error: errMessage(e) });
      return null;
    }
  },

  async patchType(id, patch) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getIssueTypesSnapshot(projectId);
    setIssueTypes(
      projectId,
      snapshot.map((t) => (t.id === id ? { ...t, ...patch } : t)),
    );
    set({ error: null });
    try {
      const updated = await api.updateIssueType(id, patch);
      setIssueTypesSorted(
        projectId,
        getIssueTypesSnapshot(projectId).map((t) => (t.id === id ? updated : t)),
      );
    } catch (e) {
      rejected("Type saved", e, () => setIssueTypes(projectId, snapshot));
    }
  },

  async deleteType(id, reassignTo) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getIssueTypesSnapshot(projectId);
    setIssueTypes(projectId, snapshot.filter((t) => t.id !== id));
    set({ error: null });
    try {
      await api.deleteIssueType(projectId, id, reassignTo);
      toast.success("Type deleted");
    } catch (e) {
      rejected("Type deleted", e, () => setIssueTypes(projectId, snapshot));
    }
  },

  async reorderTypes(orderedIds) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getIssueTypesSnapshot(projectId);
    const rank = new Map(orderedIds.map((id, i) => [id, i]));
    setIssueTypes(
      projectId,
      // Ranked order is the point of the optimistic write, so it must survive
      // the catalog's sort_order normalization until the server answers.
      [...snapshot].sort((a, b) => (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0)),
    );
    set({ error: null });
    try {
      setIssueTypesSorted(projectId, await api.reorderIssueTypes(projectId, orderedIds));
    } catch (e) {
      rejected("Types reordered", e, () => setIssueTypes(projectId, snapshot));
    }
  },

  // --- workflow states ------------------------------------------------------

  async createState(body) {
    const projectId = get().projectId;
    if (!projectId) return null;
    try {
      const created = await api.createState(projectId, body);
      upsertState(projectId, created);
      return created;
    } catch (e) {
      toast.error(errMessage(e));
      set({ error: errMessage(e) });
      return null;
    }
  },

  async patchState(id, patch) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getStatesSnapshot(projectId);
    setStates(
      projectId,
      snapshot.map((s) => (s.id === id ? { ...s, ...patch } : s)),
    );
    set({ error: null });
    try {
      const updated = await api.updateState(id, patch);
      upsertState(projectId, updated);
    } catch (e) {
      rejected("State saved", e, () => setStates(projectId, snapshot));
    }
  },

  async deleteState(id, reassignTo) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getStatesSnapshot(projectId);
    removeState(projectId, id);
    set({ error: null });
    try {
      await api.deleteState(projectId, id, reassignTo);
      toast.success("State deleted");
    } catch (e) {
      rejected("State deleted", e, () => setStates(projectId, snapshot));
    }
  },

  async reorderStates(orderedIds) {
    const projectId = get().projectId;
    if (!projectId) return;
    const snapshot = getStatesSnapshot(projectId);
    const rank = new Map(orderedIds.map((id, i) => [id, i]));
    setStates(
      projectId,
      [...snapshot].sort(
        (a, b) => (rank.get(a.id ?? "") ?? 0) - (rank.get(b.id ?? "") ?? 0),
      ),
    );
    set({ error: null });
    try {
      setStatesSorted(projectId, await api.reorderStates(projectId, orderedIds));
    } catch (e) {
      rejected("States reordered", e, () => setStates(projectId, snapshot));
    }
  },
}));

/**
 * Settle a rejected catalog write. Only a failed write runs `rollback`: a
 * committed write whose catalog re-read failed keeps what Apollo normalized
 * and evicted, says it was saved, and leaves only the read to retry.
 */
function rejected(done: string, error: unknown, rollback: () => void): void {
  const committed = mutationFailurePhase(error) === "refresh";
  if (!committed) rollback();
  const message = committed
    ? `${done}. The workflow catalog could not refresh: ${errMessage(error)}`
    : errMessage(error);
  useSettingsStore.setState({ error: message });
  toast.error(message);
}
