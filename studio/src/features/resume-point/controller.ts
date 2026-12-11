import { studioApolloClient } from "../../shared/apollo/client";
import {
  LoadResumePointDocument, UpdateResumePointDocument,
} from "../settings/generated/resumePoint.documents";
import { useStudioStore } from "../projects";
import { useClientStore } from "../workspace-state";
import { subscribeStudioWorkspaceTargets } from "../workspace-state/studioWorkspaceTarget";
import {
  clearLocalChoice, confirmWrite, noteSentPoint, observedReceipt, pendingChoiceFor,
  readLocalChoice, receipt, recordLocalChoice, serializeResumePointValue, settleLocalChoice,
} from "./localChoice";
import { adoptResumePoint, captureResumePoint, localResumePoint, parseResumePoint } from "./navigation";
import { browserWindowActive, watchWindowActivation } from "./windowActivation";

const SAVE_DELAY_MS = 200;

export async function readAndAdoptResumePoint(
  canAdopt = browserWindowActive,
  onApply?: () => void,
): Promise<boolean> {
  if (!canAdopt()) return false;
  try {
    const response = await studioApolloClient().query({
      query: LoadResumePointDocument,
      fetchPolicy: "network-only",
      context: { queryDeduplication: false },
    });
    const row = response.data?.resume_point_setting;
    if (!canAdopt()) return false;
    const selectedProjectId = useStudioStore.getState().selectedProjectId;
    // Restore a pending choice when the shared point is absent or already
    // known. Startup restores it from this Mac's own navigation first.
    const local = row ? pendingChoiceFor(row) : readLocalChoice();
    if (local) {
      // Live navigation already shows the choice unless startup opened the
      // default project while the window was in the background.
      if (selectedProjectId === local.projectId &&
          useClientStore.getState().selectedModuleId === local.moduleId) return true;
      onApply?.();
      return await adoptResumePoint(localResumePoint(local.projectId, local.moduleId), canAdopt);
    }
    if (!row) return false;
    if (receipt(row) === observedReceipt() && selectedProjectId) return true;
    const point = parseResumePoint(row.value);
    if (!point) return false;
    onApply?.();
    if (!await adoptResumePoint(point, canAdopt)) return false;
    settleLocalChoice(row);
    return true;
  } catch {
    return false;
  }
}

export function watchResumePoint(): () => void {
  let generation = 0;
  let disposed = false;
  let adoption: number | null = null;
  let lastNavigation = serializeResumePointValue(captureResumePoint());
  // An unsaved choice from an earlier page is still eligible for a save on activation.
  let lastStored = readLocalChoice() ? "" : lastNavigation;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let writes: Promise<void> = Promise.resolve();

  const save = () => {
    clearTimeout(timer);
    timer = undefined;
    const point = captureResumePoint();
    const serialized = serializeResumePointValue(point);
    const choiceAt = readLocalChoice()?.at ?? null;
    if (!point) return;
    if (lastStored === serialized) {
      // Nothing new: once the last write lands, the stored point matches.
      writes = writes.then(() => { if (lastStored === serialized) clearLocalChoice(choiceAt); });
      return;
    }
    lastStored = serialized;
    noteSentPoint(point);
    writes = writes.then(async () => {
      try {
        const result = await studioApolloClient().mutate({
          mutation: UpdateResumePointDocument,
          variables: { value: point },
        });
        const row = result.data?.update_resume_point_setting;
        if (row && !disposed) confirmWrite(row, choiceAt);
      } catch {
        if (lastStored === serialized) lastStored = "";
      }
    });
  };

  const changed = () => {
    if (adoption !== null || !activation.active()) return;
    const point = captureResumePoint();
    const serialized = serializeResumePointValue(point);
    if (serialized === lastNavigation) return;
    lastNavigation = serialized;
    if (point) recordLocalChoice(point.projectId, point.moduleId);
    generation += 1;
    clearTimeout(timer);
    timer = setTimeout(save, SAVE_DELAY_MS);
  };
  const stopWorkspace = useClientStore.subscribe((state, prior) => {
    if (state.selectedTaskId !== prior.selectedTaskId ||
        state.selectedModuleId !== prior.selectedModuleId) changed();
  });
  const stopProject = useStudioStore.subscribe((state, prior) => {
    if (state.selectedProjectId !== prior.selectedProjectId) changed();
  });
  const stopTargets = subscribeStudioWorkspaceTargets(changed);

  const activate = async () => {
    if (!activation.active()) return;
    const request = ++generation;
    if (timer !== undefined) save();
    await writes;
    // The callback guards both the network reply and existing async navigation.
    const current = () => !disposed && request === generation && activation.active();
    if (!current()) return;
    const decided = await readAndAdoptResumePoint(current, () => { adoption = request; });
    if (adoption === request) adoption = null;
    if (request !== generation) return;
    lastNavigation = serializeResumePointValue(captureResumePoint());
    if (!readLocalChoice()) {
      lastStored = lastNavigation;
      return;
    }
    // Retry the pending save after a successful read confirms it still
    // applies. An unread point may be another Mac's change.
    lastStored = "";
    if (decided) save();
  };
  const onFocus = () => { void activate(); };
  const onBlur = () => {
    generation += 1;
    if (timer !== undefined) save();
  };
  // Leaving the page cannot wait for the save delay.
  const onPageHide = () => { if (timer !== undefined) save(); };
  const interruptAdoption = () => {
    if (adoption === null) return;
    // Adoption may already have restored remembered targets before user input arrives.
    lastNavigation = serializeResumePointValue(captureResumePoint());
    generation += 1;
    adoption = null;
  };
  const activation = watchWindowActivation(onFocus, onBlur);
  window.addEventListener("pointerdown", interruptAdoption, true);
  window.addEventListener("keydown", interruptAdoption, true);
  window.addEventListener("pagehide", onPageHide);
  return () => {
    disposed = true;
    clearTimeout(timer);
    stopWorkspace();
    stopProject();
    stopTargets();
    window.removeEventListener("pointerdown", interruptAdoption, true);
    window.removeEventListener("keydown", interruptAdoption, true);
    window.removeEventListener("pagehide", onPageHide);
    activation.stop();
  };
}
