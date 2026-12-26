/**
 * Where the person is, and the way back. Pure: the browser half is
 * `usePhoneNavigation`. Every layout draws from this one state, so turning an
 * iPad or narrowing its window changes nothing here.
 */

export type Place =
  /** `moduleId` null is the All tab. */
  | { readonly screen: "home"; readonly moduleId: string | null }
  | { readonly screen: "search" }
  /** `documentId` is the open document's tab; without it, the ticket's own details. */
  | { readonly screen: "ticket"; readonly ticketId: string; readonly documentId?: string }
  | AgentPlace
  | ChangesPlace
  /** What waits in every module, with nothing opened from it. */
  | { readonly screen: "now" };

/** The agent screen: of a ticket, whichever run it shows, or of one conversation. */
export type AgentPlace =
  /** `runId` names one chat of the ticket; without it, the one the ticket shows. */
  | { readonly screen: "agent"; readonly ticketId: string; readonly runId?: string }
  | { readonly screen: "conversation"; readonly runId: string };

/** The review of one checkout. */
export interface ChangesPlace {
  readonly screen: "changes";
  readonly moduleId: string;
  /** The ticket whose worktree it is; null is the module's own checkout. */
  readonly ticketId: string | null;
  readonly file?: string;
}

export interface NavigationState {
  readonly place: Place;
  /** Oldest first. Empty on the first screen. */
  readonly trail: readonly Place[];
  /** While Now is open: how long the trail was before. What stood there last is the way back. */
  readonly nowFrom?: number;
}

export const FIRST_PLACE: NavigationState = {
  place: { screen: "home", moduleId: null },
  trail: [],
};

/** One key per screen the person can return to; its scroll position hangs on it. */
export function placeKey(place: Place): string {
  switch (place.screen) {
    case "home": return `home:${place.moduleId ?? "all"}`;
    case "search": return "search";
    case "now": return "now";
    case "conversation": return `conversation:${place.runId}`;
    case "changes": return `changes:${place.ticketId ?? place.moduleId}:${place.file ?? ""}`;
    case "ticket": return `ticket:${place.ticketId}${place.documentId ? `:${place.documentId}` : ""}`;
    case "agent": return `agent:${place.ticketId}${place.runId ? `:${place.runId}` : ""}`;
  }
}

export function samePlace(a: Place, b: Place): boolean {
  return placeKey(a) === placeKey(b);
}

/** The ticket a place belongs to, whichever of its tabs is open. */
export function placeTicketId(place: Place): string | null {
  return "ticketId" in place ? place.ticketId : null;
}

/** Drops Now once the person has gone back past where it was opened. */
function settled({ nowFrom, ...state }: NavigationState): NavigationState {
  return nowFrom !== undefined && state.trail.length > nowFrom ? { ...state, nowFrom } : state;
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
  // Out of Now there is one way back, and it is not a row in Now's list.
  const leavesNow = state.nowFrom !== undefined && state.trail.length === state.nowFrom + 1;
  if (previous && samePlace(previous, place) && !leavesNow) return goBack(state);
  // The first screen stays below, or there would be no way back to it.
  if (options.replace && previous) return { ...state, place };
  return { ...state, place, trail: [...state.trail, state.place] };
}

export function goBack(state: NavigationState): NavigationState {
  const previous = state.trail.at(-1);
  if (!previous) return state;
  return settled({ ...state, place: previous, trail: state.trail.slice(0, -1) });
}

/** A tab is a view of home, not a step away from it. */
export function selectModule(state: NavigationState, moduleId: string | null): NavigationState {
  if (state.place.screen !== "home" || state.place.moduleId === moduleId) return state;
  return { ...state, place: { screen: "home", moduleId } };
}

export function homeAt(moduleId: string | null): NavigationState {
  return { place: { screen: "home", moduleId }, trail: [] };
}

/**
 * One thing of a module, chosen from its list: the module stays the one way
 * back. Reopened after a while, `steps` are the ways back it had before.
 */
export function inModule(moduleId: string, place: Place | null, steps: readonly Place[] = []): NavigationState {
  const home: Place = { screen: "home", moduleId };
  return place && place.screen !== "home" ? { place, trail: [home, ...steps] } : { place: home, trail: [] };
}

/** What was opened on the way from the module's list to this place, oldest first. */
export function stepsBefore({ trail }: NavigationState): readonly Place[] {
  const afterHome = trail.map(({ screen }) => screen).lastIndexOf("home") + 1;
  return trail.slice(afterHome).filter(({ screen }) => screen !== "search" && screen !== "now");
}

/** The module whose list the person came from. */
export function moduleInTrail({ place, trail }: NavigationState): string | null {
  const home = [...trail, place].reverse().find((step) => step.screen === "home");
  return home?.moduleId ?? null;
}

/** All in place of every module's home that is not one of these, here and on the way back. */
export function onlyHomesOf(moduleIds: ReadonlySet<string>, state: NavigationState): NavigationState {
  const isLost = (step: Place) =>
    step.screen === "home" && step.moduleId !== null && !moduleIds.has(step.moduleId);
  if (![state.place, ...state.trail].some(isLost)) return state;
  const shown = (step: Place) => (isLost(step) ? FIRST_PLACE.place : step);
  return { ...state, place: shown(state.place), trail: state.trail.map(shown) };
}

/** Another tab of the same thing: a view of it, not a step away from it. */
export function showInstead(state: NavigationState, place: Place): NavigationState {
  return samePlace(state.place, place) ? state : { ...state, place };
}

export const isNowOpen = (state: NavigationState) => state.nowFrom !== undefined;

/** Opens Now over where the person is, on `first` when something waits. */
export function openNow(state: NavigationState, first: Place | null): NavigationState {
  if (isNowOpen(state)) return first ? pickInNow(state, first) : state;
  return {
    place: first ?? { screen: "now" },
    trail: [...state.trail, state.place],
    nowFrom: state.trail.length,
  };
}

/** Another row of Now: through any number of them, the way back stays the same one. */
export function pickInNow(state: NavigationState, place: Place): NavigationState {
  if (state.nowFrom === undefined) return state;
  return { place, trail: state.trail.slice(0, state.nowFrom + 1), nowFrom: state.nowFrom };
}

/** Where leaving Now returns to, or null while Now is closed. */
export function placeBeforeNow(state: NavigationState): Place | null {
  return state.nowFrom === undefined ? null : state.trail[state.nowFrom] ?? null;
}

export function closeNow(state: NavigationState): NavigationState {
  const place = placeBeforeNow(state);
  return place ? { place, trail: state.trail.slice(0, state.nowFrom) } : state;
}
