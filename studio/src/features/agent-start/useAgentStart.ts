import { useCallback, useMemo } from "react";
import type { WorkItem } from "../../shared/api/types";
import { nameChatDevices, type ChatDeviceChoices } from "../agent-chat/server-mode/useChatDeviceChoices";
import { useRunHostChip, useRunHostOverride } from "../agents/run-host";
import type { ChosenRunHost } from "../agents/terminal";
import {
  launchChoiceTarget,
  resolveSavedLaunch,
  saveLaunchChoice,
  savedForStage,
  savedForTicket,
  useLaunchChoices,
} from "../settings";
import { getWorkItemSnapshot } from "../work-items";
import { useProviderCatalogQuery } from "../workflows";
import { editStartDraft, readStartDraft, useStartDraft, type StartDraft } from "./startDraft";
import {
  choiceOf,
  defaultLaunch,
  supportedEffort,
  type FoundModel,
  type StartMac,
} from "./startModel";
import { launchPickFor, savedLaunchFor, startPlan, type StartInputs, type StartScope } from "./startPlan";
import { reportChoiceSave, useFavoriteModels } from "./useFavoriteModels";
import { useStartMacs } from "./useStartMacs";
import { useStartRun } from "./useStartRun";

export interface StageBinding {
  readonly agent?: string | null;
  readonly model?: string | null;
  readonly reasoning?: string | null;
}

/** The ticket, then its parents, as Rust walks them. */
function lineageOf(task: WorkItem): string[] {
  const ids = [task.id];
  let parent = task.parent_id;
  while (parent && !ids.includes(parent)) {
    ids.push(parent);
    parent = getWorkItemSnapshot(parent)?.parent_id ?? null;
  }
  return ids;
}

/** Everything the start box shows and does for one ticket. */
export function useAgentStart(task: WorkItem, moduleId: string, binding: StageBinding | null) {
  const draft = useStartDraft(task.id);
  const choices = useLaunchChoices();
  const { macs, refreshFolders } = useStartMacs(moduleId);
  const { favorites, toggleFavorite } = useFavoriteModels();
  const catalog = useProviderCatalogQuery().data;
  const chip = useRunHostChip();
  const override = useRunHostOverride();
  const run = useStartRun(task, moduleId);

  const stage = useMemo(
    () => ({ issueTypeId: task.issue_type, stateId: task.state ?? "" }),
    [task.issue_type, task.state],
  );
  const own = savedForTicket(choices, task.id);
  const inputs: StartInputs = {
    draft,
    own,
    saved: resolveSavedLaunch(choices, lineageOf(task), savedForStage(choices, stage.issueTypeId, stage.stateId)),
    fallback: defaultLaunch(binding, catalog?.global_default),
    macs,
    defaultHost: chip.kind === "loading" ? null
      : chip.kind === "host" && chip.label === "Chat" ? "t3_thread" : "terminal",
    stage,
  };
  const plan = startPlan(inputs);

  /** Change the next start, and what its scope saved with it. */
  const change = useCallback((next: Partial<StartDraft>) => {
    editStartDraft(task.id, next);
    const edited = { ...inputs, draft: readStartDraft(task.id) };
    const changed = startPlan(edited);
    // A choice its Mac cannot run is not saved for later starts until fixed.
    if (changed.scope === "run" || changed.problem) return;
    void saveLaunchChoice(
      changed.scope === "ticket" ? { kind: "ticket", issueId: task.id } : { kind: "stage", ...stage },
      savedLaunchFor(changed, edited.draft.host ?? own?.host),
    ).catch(reportChoiceSave);
  }, [inputs, own, stage, task.id]);

  const chooseModel = (found: FoundModel) =>
    change({ choice: choiceOf(found, supportedEffort(found.model, plan.effort)) });
  const chooseEffort = (effort: string) => {
    if (plan.found) change({ choice: choiceOf(plan.found, effort) });
  };
  const chooseMac = (mac: StartMac) => {
    if (mac.macId) change({ macId: mac.macId });
  };
  const chooseHost = (host: ChosenRunHost, chatEnvironmentId?: string) => change({ host, chatEnvironmentId });

  const chooseScope = (scope: StartScope) => {
    const ticket = { kind: "ticket", issueId: task.id } as const;
    if (scope !== "ticket" && own) {
      // What the ticket had saved stays on show for this start.
      editStartDraft(task.id, {
        choice: draft.choice ?? own.choice,
        macId: draft.macId ?? own.macId,
        host: draft.host ?? own.host,
      });
      void saveLaunchChoice(ticket, null).catch(reportChoiceSave);
    }
    change({ scope: scope === "stage" ? launchChoiceTarget({ kind: "stage", ...stage }) : scope });
  };

  const starting = draft.starting ?? (run.preparing ? "run" : undefined);
  const start = (justChat: boolean) => {
    if (starting || plan.problem) return;
    // A run meant for another Mac never falls back to this one.
    if (!plan.mac.isLocal && !plan.mac.destination) return;
    run.start({
      pick: launchPickFor(plan, draft, justChat),
      ...(plan.mac.destination
        ? { destination: plan.mac.destination }
        : { host: draft.host, chatEnvironmentId: draft.chatEnvironmentId }),
    });
  };

  const devices: ChatDeviceChoices | null =
    macs.length === 1 && override.offered && override.chatDevices && nameChatDevices(override.chatDevices)
      ? override.chatDevices : null;

  return {
    draft, plan, macs, favorites, starting, devices,
    /** This Mac offers chat at all; without it every start is a terminal. */
    chatOffered: override.offered || (chip.kind === "host" && chip.label === "Chat"),
    chatNote: override.offered ? override.chatNote : null,
    hasSavedTicketChoice: Boolean(own),
    startingOn: run.startingOn,
    folderPrompt: run.prompt,
    setNote: (note: string) => editStartDraft(task.id, { note }),
    expand: () => editStartDraft(task.id, { expanded: true }),
    refreshFolders,
    chooseModel, chooseEffort, chooseMac, chooseHost, chooseScope, toggleFavorite, start,
  };
}

export type AgentStart = ReturnType<typeof useAgentStart>;
