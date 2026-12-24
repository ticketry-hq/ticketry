import type { ScopedWorkflowSettings, State } from "../../../shared/api/types";
import { compareStateOrder } from "../../../shared/utilities/display";

export type IdentifiedState = State & { id: string };

/** The item's workflow states in order, excluding off-track cancellation. */
export function workflowTrack(
  states: readonly State[],
  workflow: ScopedWorkflowSettings | undefined,
): IdentifiedState[] {
  const ids = new Set<string>();
  if (workflow?.start_state_id) ids.add(workflow.start_state_id);
  for (const transition of workflow?.transitions ?? []) {
    ids.add(transition.from_state_id);
    ids.add(transition.to_state_id);
  }
  return states
    .filter((state): state is IdentifiedState =>
      state.id !== null && ids.has(state.id) && state.group !== "cancelled")
    .sort(compareStateOrder);
}

/** The states a person may move an item to from `stateId`. */
export function permittedStateIds(
  workflow: ScopedWorkflowSettings | undefined,
  stateId: string | null | undefined,
): Set<string> {
  const ids = new Set<string>();
  if (!stateId) return ids;
  for (const transition of workflow?.transitions ?? []) {
    if (transition.from_state_id === stateId) ids.add(transition.to_state_id);
  }
  return ids;
}

/** Permitted destinations outside the track (Cancelled), in order. */
export function offTrackStates(
  states: readonly State[],
  track: readonly IdentifiedState[],
  permitted: ReadonlySet<string>,
): IdentifiedState[] {
  const trackIds = new Set(track.map((state) => state.id));
  return states
    .filter((state): state is IdentifiedState =>
      state.id !== null && permitted.has(state.id) && !trackIds.has(state.id))
    .sort(compareStateOrder);
}
