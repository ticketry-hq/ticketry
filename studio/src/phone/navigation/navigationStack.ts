/** Where the person is, and the way back. Pure: the browser half is `usePhoneNavigation`. */

export type Place =
  /** `moduleId` null is the All tab. */
  | { readonly screen: "home"; readonly moduleId: string | null }
  | { readonly screen: "search" }
  | { readonly screen: "ticket"; readonly ticketId: string }
  | AgentPlace;

/** The agent screen: of a ticket, whichever run it shows, or of one conversation. */
export type AgentPlace =
  | { readonly screen: "agent"; readonly ticketId: string }
  | { readonly screen: "conversation"; readonly runId: string };

export interface NavigationState {
  readonly place: Place;
  /** Oldest first. Empty on the first screen. */
  readonly trail: readonly Place[];
}

export const FIRST_PLACE: NavigationState = {
  place: { screen: "home", moduleId: null },
  trail: [],
};

/** One key per screen the person can return to; its scroll position hangs on it. */
export function placeKey(place: Place): string {
  if (place.screen === "home") return `home:${place.moduleId ?? "all"}`;
  if (place.screen === "search") return "search";
  if (place.screen === "conversation") return `conversation:${place.runId}`;
  return `${place.screen}:${place.ticketId}`;
}

export function samePlace(a: Place, b: Place): boolean {
  return placeKey(a) === placeKey(b);
}

/**
 * Opening the place just left goes back to it. A ticket and its agent link to
 * each other, so without this rule the way home would grow with every glance.
 */
export function openPlace(
  state: NavigationState,
  place: Place,
  options: { replace?: boolean } = {},
): NavigationState {
  if (samePlace(state.place, place)) return state;
  const previous = state.trail.at(-1);
  if (previous && samePlace(previous, place)) return goBack(state);
  // The first screen stays below, or there would be no way back to it.
  if (options.replace && previous) return { ...state, place };
  return { place, trail: [...state.trail, state.place] };
}

export function goBack(state: NavigationState): NavigationState {
  const previous = state.trail.at(-1);
  if (!previous) return state;
  return { place: previous, trail: state.trail.slice(0, -1) };
}

/** A tab is a view of home, not a step away from it. */
export function selectModule(state: NavigationState, moduleId: string | null): NavigationState {
  if (state.place.screen !== "home" || state.place.moduleId === moduleId) return state;
  return { ...state, place: { screen: "home", moduleId } };
}

export function homeAt(moduleId: string | null): NavigationState {
  return { place: { screen: "home", moduleId }, trail: [] };
}
