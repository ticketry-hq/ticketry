import { preloadLiveRunStatus } from "../../features/agents/status/stream/liveRunPreload";
import { loadOnboardingState } from "../onboarding/onboardingStore";
import { loadModuleLinks } from "../../features/module-links";
import { loadProjects, useStudioStore } from "../../features/projects";
import { resolveDefaultProject } from "../../features/studio/lib/defaultProject";
import { loadKeybindingOverrides } from "../navigation/keymapSettings";
import { readAndAdoptResumePoint } from "../../features/resume-point/controller";
import { recordStartupStage } from "./startupTrace";
import {
  useClientStore,
} from "../../state/clientStore";

export type BootstrapOutcome = "provisioning" | "unavailable" | "ready";

/** Restore the Person’s navigation or open the installation project. */
export async function bootstrapStudio(): Promise<BootstrapOutcome> {
  try {
    recordStartupStage("frontend-bootstrap-started");
    await loadBootstrapData();
    recordStartupStage("frontend-bootstrap-data-loaded");
    await restoreWorkspace();
    recordStartupStage("frontend-workspace-restored");
    return "ready";
  } catch (error) {
    recordStartupStage("frontend-bootstrap-failed");
    console.warn("[BootstrapGate] installation project resolve failed", error);
    return error instanceof TypeError ? "unavailable" : "provisioning";
  }
}

async function loadBootstrapData(): Promise<void> {
  await Promise.all([
    // The project list has to be in the cache before the installation project
    // can be resolved from it.
    loadProjects(),
    // Module folders gate module selection and every launch, so the links are
    // read before the restored workspace asks for one.
    loadModuleLinks(),
    loadKeybindingOverrides(),
    // Never rejects: the store swallows its own failure so a flaky project
    // endpoint cannot flip the bootstrap outcome away from "ready".
    loadOnboardingState(),
  ]);
}

async function restoreWorkspace(): Promise<void> {
  if (await readAndAdoptResumePoint()) {
    const projectId = useStudioStore.getState().selectedProjectId;
    if (projectId) await preloadLiveRunStatus(projectId);
    return;
  }
  const project = await resolveDefaultProject();
  await Promise.all([
    useStudioStore.getState().selectProject(project.id),
    // Concurrent with the selection, so it costs no serial time: the point is
    // only that the live-run holding is filled before the shell first renders.
    preloadLiveRunStatus(project.id),
  ]);

  // Recovery stays reachable from the footer when no remembered module exists.
  useClientStore.getState().setEditViewZone("stories");
}
