import { useQuery } from "@apollo/client/react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Module, Project, ProjectCreate, ProjectPatch } from "../../../shared/api/types";
import { compactWorktrackerId, publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import {
  WorkTrackerProjectOpenDocument,
  WorkTrackerProjectsDocument,
} from "../generated/projects.documents";
import type { WorkTrackerProjectsQuery } from "../generated/projects.documents";
import {
  createProject as writeProject,
  deleteProject as removeProject,
  updateProject as writeProjectUpdate,
} from "../mutationTransport";
import {
  modulesFromProjectOpen,
  projectsFromResult,
  readOnboardingProjects,
  readProjects,
  readProjectOpen,
} from "./readTransport";

const EMPTY_PROJECTS: Project[] = [];
const EMPTY_MODULES: Module[] = [];

export function getProjectsSnapshot(): Project[] {
  const data = studioApolloClient().readQuery({ query: WorkTrackerProjectsDocument });
  return data ? projectsFromResult(data) : [];
}

export function getModulesSnapshot(projectId: string | null): Module[] {
  if (!projectId) return [];
  const data = studioApolloClient().readQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: compactWorktrackerId(projectId) },
    optimistic: true,
  });
  return data ? modulesFromProjectOpen(data) : [];
}

export async function loadProjects(): Promise<Project[]> {
  const projects = await readProjects();
  seedProjects(projects);
  return projects;
}

export async function loadModules(
  projectId: string,
  options: { readonly queryDeduplication?: boolean } = {},
): Promise<Module[]> {
  const opened = await readProjectOpen(projectId, "network-only", options);
  studioApolloClient().writeQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: compactWorktrackerId(projectId) },
    data: opened.data,
  });
  const ordered = opened.modules;
  seedModules(projectId, ordered);
  return ordered;
}

export function useCachedProjects(): Project[] {
  const query = useQuery(WorkTrackerProjectsDocument, {
    client: studioApolloClient(),
    fetchPolicy: "cache-only",
  });
  return query.data ? projectsFromResult(query.data) : EMPTY_PROJECTS;
}

export function useCachedModules(projectId: string | null): Module[] {
  const query = useQuery(
    WorkTrackerProjectOpenDocument,
    projectId
      ? {
          variables: { projectId: compactWorktrackerId(projectId) },
          client: studioApolloClient(),
          fetchPolicy: "cache-only",
        }
      : { client: studioApolloClient(), skip: true, variables: { projectId: "" } },
  );
  return projectId && query.data
    ? modulesFromProjectOpen(query.data)
    : EMPTY_MODULES;
}

export function useProjectsQuery() {
  const query = useQuery(WorkTrackerProjectsDocument, { client: studioApolloClient() });
  return {
    ...query,
    data: query.data ? projectsFromResult(query.data) : undefined,
    isPending: query.loading,
  };
}

/** A failed read and its retry belong to one project; neither carries across a project switch. */
interface ProjectReadFailure { readonly projectId: string; readonly error: Error }
interface ProjectReadRetry { readonly projectId: string; readonly attempt: number }

export function useModulesQuery(projectId: string | null) {
  const [loading, setLoading] = useState(Boolean(projectId));
  const [failure, setFailure] = useState<ProjectReadFailure>();
  const [retryRequest, setRetryRequest] = useState<ProjectReadRetry>();
  const currentProjectId = useRef(projectId);
  currentProjectId.current = projectId;
  const attempt = projectId && retryRequest?.projectId === projectId ? retryRequest.attempt : 0;
  const query = useQuery(
    WorkTrackerProjectOpenDocument,
    projectId
      ? {
          variables: { projectId: compactWorktrackerId(projectId) },
          client: studioApolloClient(),
          fetchPolicy: "cache-only",
        }
      : { client: studioApolloClient(), skip: true, variables: { projectId: "" } },
  );
  useEffect(() => {
    if (!projectId) {
      setLoading(false);
      return;
    }
    if (query.data) {
      setLoading(false);
      return;
    }
    let active = true;
    setLoading(true);
    setFailure((current) => current?.projectId === projectId ? undefined : current);
    void loadModules(projectId).then(
      () => { if (active) setFailure(undefined); },
      (cause: unknown) => {
        if (active) setFailure({ projectId, error: cause instanceof Error ? cause : new Error(String(cause)) });
      },
    ).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [projectId, query.data, attempt]);
  /** Re-reads this render's project only; a retry issued after a project switch is ignored. */
  const retry = useCallback(() => {
    if (!projectId || currentProjectId.current !== projectId) return;
    setRetryRequest((current) => ({ projectId,
      attempt: (current?.projectId === projectId ? current.attempt : 0) + 1 }));
  }, [projectId]);
  // `loading` starts true and is only cleared by the effect above, which runs
  // after the first paint. Bootstrap has usually already loaded this project,
  // so the cache can answer on that first render — reporting "pending" anyway
  // would blank the module tabs for a frame the render storm can stretch into
  // a visible delay. The cache answering is the end of pending.
  const pending = loading && !query.data;
  return {
    ...query,
    data: projectId && query.data
      ? modulesFromProjectOpen(query.data)
      : undefined,
    error: (failure?.projectId === projectId ? failure.error : undefined) ?? query.error,
    loading: pending,
    isPending: pending,
    retry,
  };
}

export async function createProjectRecord(body: ProjectCreate): Promise<Project> {
  const created = await writeProject(body);
  const projects = getProjectsSnapshot();
  seedProjects(projects.some((project) => project.id === created.id)
    ? projects
    : [...projects, created]);
  return created;
}

export async function updateProjectRecord(
  id: string,
  patch: ProjectPatch,
): Promise<Project> {
  const updated = await writeProjectUpdate(id, patch);
  seedProjects(getProjectsSnapshot().map((project) =>
    project.id === id ? updated : project
  ));
  return updated;
}

export async function deleteProjectRecord(id: string): Promise<void> {
  await removeProject(id);
  studioApolloClient().cache.evict({
    id: studioApolloClient().cache.identify({
      __typename: "WorktrackerProject",
      id: compactWorktrackerId(id),
    }),
  });
  studioApolloClient().cache.gc();
  seedProjects(getProjectsSnapshot().filter((project) => project.id !== id));
}

export function seedProjects(projects: Project[]): void {
  studioApolloClient().writeQuery({
    query: WorkTrackerProjectsDocument,
    data: {
      projects: {
        __typename: "WorktrackerProjectConnection",
        nodes: projects.map((project, index) => ({
          __typename: "WorktrackerProject",
          id: publicWorktrackerId(project.id),
          name: project.name,
          slug: project.slug,
          description: project.description,
          created_at: new Date(index).toISOString(),
        })),
      },
    } as unknown as WorkTrackerProjectsQuery,
  });
}

export function seedModules(projectId: string, modules: Module[]): void {
  const variables = { projectId: compactWorktrackerId(projectId) };
  const current = studioApolloClient().readQuery({
    query: WorkTrackerProjectOpenDocument,
    variables,
  });
  if (!current) return;
  studioApolloClient().writeQuery({
    query: WorkTrackerProjectOpenDocument,
    variables,
    data: {
      ...current,
      modules: {
        ...current.modules,
        nodes: modules.map((module, index) => ({
          __typename: "WorktrackerIssue" as const,
          id: publicWorktrackerId(module.id),
          name: module.name,
          project_id: publicWorktrackerId(module.project_id),
          sequence_id: module.sequence_id,
          is_archived: module.is_archived,
          state_revision: current.modules.nodes.find((row) => publicWorktrackerId(row.id) === module.id)?.state_revision ?? 0,
          issue_type: publicWorktrackerId(module.issue_type),
          rank: String(index),
          project: {
            __typename: "WorktrackerProject" as const,
            id: publicWorktrackerId(projectId),
            slug: current.project.nodes[0]?.slug ?? module.key.split("-")[0] ?? "",
          },
        })),
      },
    },
  });
}

export { readOnboardingProjects, readProjectOpen };
