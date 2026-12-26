import type { FavoriteLaunchModel, LaunchChoice } from "../../../runtime/launchOptions";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";

/** What one ticket or stage saved. An absent field follows the next level up. */
export interface SavedLaunch {
  readonly choice?: LaunchChoice;
  readonly macId?: string;
  readonly host?: "terminal" | "t3_thread";
}

/** Every start choice this person saved: per ticket, per stage, and the stars. */
export interface LaunchChoices {
  readonly tickets: Readonly<Record<string, SavedLaunch>>;
  readonly stages: Readonly<Record<string, SavedLaunch>>;
  /** Undefined until the person stars or unstars a model here. */
  readonly favorites?: readonly FavoriteLaunchModel[];
}

export const NO_LAUNCH_CHOICES: LaunchChoices = { tickets: {}, stages: {} };

export type LaunchChoiceTarget =
  | { readonly kind: "ticket"; readonly issueId: string }
  | { readonly kind: "stage"; readonly issueTypeId: string; readonly stateId: string };

export function launchChoiceTarget(target: LaunchChoiceTarget): string {
  return target.kind === "ticket"
    ? `ticket:${target.issueId}`
    : `stage:${target.issueTypeId}:${target.stateId}`;
}

export function decodeLaunchChoices(value: unknown): LaunchChoices {
  if (!value || typeof value !== "object") return NO_LAUNCH_CHOICES;
  const { tickets, stages, favorites } = value as Partial<LaunchChoices>;
  return {
    tickets: tickets ?? {},
    stages: stages ?? {},
    ...(Array.isArray(favorites) ? { favorites } : {}),
  };
}

export function savedForTicket(choices: LaunchChoices, issueId: string): SavedLaunch | undefined {
  return choices.tickets[compactWorktrackerId(issueId)];
}

export function savedForStage(
  choices: LaunchChoices, issueTypeId: string, stateId: string,
): SavedLaunch | undefined {
  return choices.stages[`${compactWorktrackerId(issueTypeId)}:${compactWorktrackerId(stateId)}`];
}

/**
 * The saved choice a start follows, as Rust resolves it: the ticket's own,
 * then its closest ancestor's, then its stage's, each field on its own.
 */
export function resolveSavedLaunch(
  choices: LaunchChoices, lineage: readonly string[], stage: SavedLaunch | undefined,
): SavedLaunch {
  return [...lineage.map((id) => savedForTicket(choices, id)), stage]
    .reduce<SavedLaunch>((found, next) => ({ ...next, ...found }), {});
}
