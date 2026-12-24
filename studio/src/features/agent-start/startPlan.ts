import type { LaunchChoice, LaunchPick } from "../../runtime/launchOptions";
import type { ChosenRunHost } from "../agents/terminal";
import { launchChoiceTarget, type SavedLaunch } from "../settings";
import type { StartDraft } from "./startDraft";
import {
  accountUsable,
  choiceOf,
  findChoice,
  missingModelTitle,
  modelTitle,
  supportedEffort,
  throughAntigravity,
  type DefaultLaunch,
  type FoundModel,
  type StartMac,
  type WantedLaunch,
} from "./startModel";
import { effortDisplayName, providerDisplayName } from "./modelNames";

export type StartScope = "run" | "ticket" | "stage";

export type StartProblem =
  /** Its Mac cannot take a run at all, or has not answered yet. */
  | { readonly kind: "mac"; readonly text: string; readonly waiting: boolean }
  /** Its Mac answered and does not have the model. */
  | { readonly kind: "model"; readonly text: string; readonly through: FoundModel | null };

export interface StartPlan {
  readonly mac: StartMac;
  readonly wanted: WantedLaunch | null;
  readonly found: FoundModel | null;
  /** "Opus 5.5 · Team"; a terminal run uses the Mac's own sign-in, so no account. */
  readonly title: string;
  readonly effort: string | null;
  readonly effortLabel: string | null;
  /** Null while the stored default is still being read. */
  readonly host: ChosenRunHost | null;
  readonly chatOnly: "antigravity" | "other-mac" | null;
  readonly scope: StartScope;
  readonly problem: StartProblem | null;
  /** What the launch carries beyond the stage's own configuration. */
  readonly choice: LaunchChoice | undefined;
}

export interface StartInputs {
  readonly draft: StartDraft;
  /** This ticket's own saved choice, for the scope it reads as. */
  readonly own: SavedLaunch | undefined;
  /** What the ticket, its parents and its stage saved, resolved together. */
  readonly saved: SavedLaunch;
  readonly fallback: DefaultLaunch | null;
  readonly macs: readonly StartMac[];
  readonly defaultHost: ChosenRunHost | null;
  readonly stage: { readonly issueTypeId: string; readonly stateId: string };
}

function macFor(macs: readonly StartMac[], macId: string | undefined): StartMac {
  const local = macs[0]!;
  if (!macId) return local;
  return macs.find((mac) => mac.macId === macId) ?? {
    macId, name: "Another Mac", isLocal: false, models: "unknown", accounts: [],
    blocked: { reason: "The Mac this is set to run on is no longer on the Board.", waiting: false },
  };
}

function problemOf(
  mac: StartMac, macs: readonly StartMac[], wanted: WantedLaunch | null,
  found: FoundModel | null, host: ChosenRunHost | null,
): StartProblem | null {
  if (mac.blocked) return { kind: "mac", text: mac.blocked.reason, waiting: mac.blocked.waiting };
  if (mac.models === "loading") {
    return { kind: "mac", text: `Checking which models ${mac.name} has…`, waiting: true };
  }
  if (mac.models !== "known" || host === "terminal" || !wanted || found) return null;
  const provider = providerDisplayName(wanted.provider);
  const signedIn = mac.accounts.some((account) => account.provider === wanted.provider && accountUsable(account));
  return {
    kind: "model",
    text: signedIn
      ? `${mac.name} doesn’t have ${missingModelTitle(wanted, macs)}`
      : `${mac.name} has no ${provider} account switched on`,
    through: throughAntigravity(mac.accounts, wanted),
  };
}

export function scopeOf({ draft, own, stage }: Pick<StartInputs, "draft" | "own" | "stage">): StartScope {
  if (draft.scope === "ticket") return "ticket";
  if (draft.scope === launchChoiceTarget({ kind: "stage", ...stage })) return "stage";
  return draft.scope === undefined && own ? "ticket" : "run";
}

/** What Run would start now: the draft over what was saved over the stage's own. */
export function startPlan(inputs: StartInputs): StartPlan {
  const { draft, saved, fallback, macs, defaultHost } = inputs;
  const mac = macFor(macs, draft.macId ?? saved.macId);
  const picked = draft.choice ?? saved.choice;
  const wanted = picked ?? fallback;
  const found = wanted ? findChoice(mac.accounts, wanted) : null;
  const chatOnly = !mac.isLocal ? "other-mac" : wanted?.provider === "agy" ? "antigravity" : null;
  const host = chatOnly ? "t3_thread" : draft.host ?? saved.host ?? defaultHost;
  const effort = found
    ? supportedEffort(found.model, wanted?.reasoning ?? found.model.defaultEffort)
    : wanted?.reasoning ?? null;
  const title = !wanted ? "Choose a model"
    : !found ? missingModelTitle(wanted, macs)
    : host === "terminal" ? found.model.name
    : modelTitle(found);
  return {
    mac,
    wanted,
    found,
    title,
    effort,
    effortLabel: effort
      ? found?.model.efforts.find((option) => option.id === effort)?.label ?? effortDisplayName(effort)
      : null,
    host,
    chatOnly,
    scope: scopeOf(inputs),
    problem: problemOf(mac, macs, wanted, found, host),
    // This Mac resolves the stage's own configuration itself; another Mac may
    // be configured differently, so it is told.
    choice: found && (picked || !mac.isLocal) ? choiceOf(found, effort) : picked,
  };
}

export function launchPickFor(plan: StartPlan, draft: StartDraft, justChat: boolean): LaunchPick {
  const note = draft.note.trim();
  return {
    ...(plan.choice ? { choice: plan.choice } : {}),
    ...(note ? { note } : {}),
    ...(justChat ? { justChat } : {}),
  };
}

/** What a saved scope keeps: the shown model and Mac, and where it runs if chosen. */
export function savedLaunchFor(plan: StartPlan, host: ChosenRunHost | undefined): SavedLaunch {
  const choice = plan.found ? choiceOf(plan.found, plan.effort) : plan.choice;
  return {
    ...(choice ? { choice } : {}),
    ...(plan.mac.macId ? { macId: plan.mac.macId } : {}),
    ...(host ? { host } : {}),
  };
}
