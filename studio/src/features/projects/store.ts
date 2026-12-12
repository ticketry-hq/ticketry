import { createApolloStore } from "../../shared/apollo/localState";
import { ApiError } from "../../shared/api/errors";
import { mutationFailurePhase } from "../../shared/apollo/declaredMutation";
import { toast } from "../../state/clientStore";
import { useClientStore } from "../../state/clientStore";
import {
  createProjectRecord,
  deleteProjectRecord,
  getModulesSnapshot,
  getProjectsSnapshot,
  loadModules,
  loadProjects,
  updateProjectRecord,
} from "./queries";
import { createWorkItem } from "../work-items";
import type {
  Module,
  Project,
  ProjectCreate,
  ProjectPatch,
  View,
} from "../../shared/api/types";
import { loadIssueTypes } from "../settings";
import { getModuleFolder } from "../module-links";
import { readRecentModule } from "../../state/persistence";
import {
  getModulePresentationsSnapshot,
  visibleModules,
} from "./modulePresentation";

const VIEWS: View[] = ["backlog", "settings"];

/** Coerce a raw URL segment to a known view, defaulting to backlog. */
export function normalizeView(raw: string | undefined): View {
  return raw && (VIEWS as string[]).includes(raw) ? (raw as View) : "backlog";
}

/** Restore a visible linked module without opening a folder prompt at startup. */
function startupModuleId(projectId: string): string | null {
  const moduleId = readRecentModule();
  if (!moduleId) return null;
  const modules = getModulesSnapshot(projectId);
  const remembered = modules.find((module) => module.id === moduleId);
  if (!remembered) return null;

  const visible = visibleModules(
    modules,
    getModulePresentationsSnapshot(projectId),
  );
  if (visible.some((module) => module.id === moduleId)) {
    return getModuleFolder(moduleId) ? moduleId : null;
  }
  return visible.find((module) => getModuleFolder(module.id))?.id ?? null;
}

function errMessage(e: unknown): string {
  if (e instanceof ApiError) return `${e.status}: ${e.message}`;
  return e instanceof Error ? e.message : String(e);
}

// Client-only state: which project is open and which view is active. The
// project and module lists themselves live in Apollo's normalized cache;
// components subscribe with
// useProjectsQuery/useModulesQuery.
interface StudioState {
  selectedProjectId: string | null;
  activeView: View;
  error: string | null;

  loadProjects: () => Promise<void>;
  selectProject: (id: string, options?: {
    isCurrent?: () => boolean;
    restore?: { moduleId: string | null; apply: () => void };
  }) => Promise<void>;
  setView: (view: View) => void;

  // Re-fetch + re-sort the selected project's modules (after a create, #919).
  reloadModules: () => Promise<void>;
  // Create a module in the selected project, reload the list, and return the
  // created module so the caller can auto-select it (#919 Slice A).
  createModule: (name: string) => Promise<Module | null>;
  createModuleForProjectWithError: (projectId: string, name: string) => Promise<Module>;

  // Project CRUD (#665). create appends + returns the new project (the caller
  // navigates into it); update replaces the row; delete removes it and reports
  // where to redirect when the deleted project was the open one.
  createProject: (body: ProjectCreate) => Promise<Project | null>;
  createProjectWithError: (body: ProjectCreate) => Promise<Project>;
  updateProject: (id: string, patch: ProjectPatch) => Promise<Project | null>;
  deleteProject: (id: string) => Promise<DeleteProjectResult>;
}

/**
 * Outcome of a delete. `redirect` is true only when the *selected* project was
 * removed and the caller must navigate; `targetId` is a surviving project to
 * open, or null when none remain (→ create screen).
 */
export interface DeleteProjectResult {
  redirect: boolean;
  targetId: string | null;
}

// Request identity only; project and module state remains in Apollo.
let projectSelectionGeneration = 0;

/** Current project visit identity; returning to a project invalidates previous navigation. */
export function getProjectSelectionGeneration(): number {
  return projectSelectionGeneration;
}

export const useStudioStore = createApolloStore<StudioState>("studio", (set, get) => ({
  selectedProjectId: null,
  activeView: "backlog",
  error: null,

  async loadProjects() {
    try {
      await loadProjects();
    } catch {
      // Load state and errors live on the query; callers that render them
      // subscribe through useProjectsQuery.
    }
  },

  async selectProject(id, options) {
    const previousProjectId = get().selectedProjectId;
    if (options?.isCurrent?.() === false) return;
    const publish = () => {
      const visit = ++projectSelectionGeneration;
      set({ selectedProjectId: id, error: null });
      useClientStore.setState({
        selectedModuleId: null,
        selectedTaskId: null,
        workspaceSelection: { kind: "task" },
      });
      return visit;
    };
    if (options?.restore) {
      const { moduleId, apply } = options.restore;
      const visit = projectSelectionGeneration;
      const isCurrent = () => visit === projectSelectionGeneration
        && get().selectedProjectId === previousProjectId && options.isCurrent?.() !== false;
      const modules = previousProjectId === id ? getModulesSnapshot(id) : await loadModules(id);
      if (!isCurrent()) return;
      // Commit the project and its remembered navigation together once
      // the requested module has finished loading.
      const commit = () => {
        if (previousProjectId !== id) publish();
        apply();
      };
      const workspace = useClientStore.getState();
      if (moduleId === null) {
        commit();
        workspace.deselectModule();
      } else if (modules.some((module) => module.id === moduleId)) {
        await workspace.selectModule(moduleId, { isCurrent, restore: { projectId: id, apply: commit } });
      }
      return;
    }
    if (previousProjectId === id) return;
    const attempt = publish();
    const isCurrent = () => attempt === projectSelectionGeneration && get().selectedProjectId === id
      && options?.isCurrent?.() !== false;
    try {
      await loadModules(id);
      if (!isCurrent()) return;
      const startupModule = startupModuleId(id);
      if (startupModule) {
        await useClientStore.getState().selectModule(startupModule, { isCurrent });
      }
    } catch (e) {
      if (isCurrent()) set({ error: errMessage(e) });
    }
  },

  setView(view) {
    if (get().activeView !== view) set({ activeView: view });
  },

  async reloadModules() {
    const id = get().selectedProjectId;
    if (!id) return;
    set({ error: null });
    try {
      await loadModules(id);
    } catch (e) {
      set({ error: errMessage(e) });
    }
  },

  async createModule(name) {
    const projectId = get().selectedProjectId;
    if (!projectId) return null;
    try {
      return await get().createModuleForProjectWithError(projectId, name);
    } catch (e) {
      toast.error(errMessage(e));
      return null;
    }
  },

  async createModuleForProjectWithError(projectId, name) {
    const issueTypes = await loadIssueTypes(projectId);
    const moduleType = issueTypes.find(
      (issueType) => issueType.level === "module" && issueType.name === "Module",
    );
    if (!moduleType) throw new Error("The Module issue type is unavailable.");
    const created = await createWorkItem(projectId, {
      name,
      issue_type_id: moduleType.id,
      parent_id: null,
    });
    // Reload so every surface adopts the server's canonical presentation order.
    await loadModules(projectId, { queryDeduplication: false }).catch(() => {});
    return created;
  },

  // --- project CRUD (#665) --------------------------------------------------

  async createProject(body) {
    try {
      return await get().createProjectWithError(body);
    } catch (e) {
      // A committed create whose projects re-read failed is saved, not
      // failed: say so, so the caller does not invite a duplicate create.
      // loadProjects retries only the read.
      if (mutationFailurePhase(e) === "refresh") {
        toast.error(`Project created. The project list could not refresh: ${errMessage(e)}`);
        return null;
      }
      // Duplicate-slug 409 (and any other failure) surfaces as a toast; the
      // caller's form stays open with its values intact.
      toast.error(errMessage(e));
      return null;
    }
  },

  async createProjectWithError(body) {
    return createProjectRecord(body);
  },

  async updateProject(id, patch) {
    try {
      return await updateProjectRecord(id, patch);
    } catch (e) {
      toast.error(errMessage(e));
      return null;
    }
  },

  async deleteProject(id) {
    const wasSelected = get().selectedProjectId === id;
    try {
      await deleteProjectRecord(id);
      toast.success("Project deleted");
    } catch (e) {
      if (mutationFailurePhase(e) !== "refresh") {
        toast.error(errMessage(e));
        return { redirect: false, targetId: null };
      }
      // The delete committed and evicted the project; only the projects
      // re-read failed. Leave it like any delete; loadProjects retries the read.
      toast.error(`Project deleted. The project list could not refresh: ${errMessage(e)}`);
    }

    if (!wasSelected) return { redirect: false, targetId: null };

    // The open project is gone: drop any selection it owned (not auto-cleared)
    // and hand the caller the first surviving project to navigate to.
    useClientStore.getState().selectionClear();
    const targetId =
      getProjectsSnapshot().find((project) => project.id !== id)?.id ?? null;
    return { redirect: true, targetId };
  },
}));
