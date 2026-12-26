import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  FIRST_PLACE,
  goBack,
  homeAt,
  openPlace,
  selectModule,
  type NavigationState,
  type Place,
} from "./navigationStack";

export interface PhoneNavigation {
  readonly state: NavigationState;
  open(place: Place, options?: { replace?: boolean }): void;
  back(): void;
  selectModule(moduleId: string | null): void;
  /** Home on one module, with nothing to go back to. */
  goHome(moduleId: string | null): void;
  /** Any other step, as one of the pure functions of `navigationStack`. */
  go(step: (now: NavigationState) => NavigationState): void;
}

const ENTRY = "ticketryPhone";
/** Longer than any browser takes to go back; past it, move without the browser. */
const RETURN_LIMIT_MS = 500;

function readEntry(value: unknown): NavigationState | null {
  const entry = (value as Record<string, unknown> | null)?.[ENTRY] as NavigationState | undefined;
  return entry?.place && Array.isArray(entry.trail) ? entry : null;
}

/** Forgets where the person was, so the next Mac does not open the last one's ticket. */
export function forgetPlace(): void {
  window.history.replaceState(null, "");
}

/** Opens the app on one screen, with home behind it. Used by the demo page. */
export function placeInHistory(place: Place): void {
  const isHome = place.screen === "home";
  const trail = isHome ? [] : [FIRST_PLACE.place];
  if (!isHome) {
    window.history.replaceState({ [ENTRY]: FIRST_PLACE }, "");
    window.history.pushState({ [ENTRY]: { place, trail } }, "");
  } else {
    window.history.replaceState({ [ENTRY]: { place, trail } }, "");
  }
}

/**
 * Each browser history entry carries the whole navigation state. Back in the
 * browser, a swipe and the Back button are then the same event, and a reload
 * reopens the same screen.
 */
export function usePhoneNavigation(
  /** The browser went back by itself, so whatever was over the screen must go too. */
  onBrowserBack: () => void,
): PhoneNavigation {
  const [state, setState] = useState(() => readEntry(window.history.state) ?? FIRST_PLACE);
  const current = useRef(state);
  /** Set while a Back is under way: a second tap must not leave the page. */
  const returning = useRef<{ then: NavigationState } | null>(null);

  const show = useCallback((next: NavigationState) => {
    current.current = next;
    setState(next);
  }, []);

  useEffect(() => {
    window.history.replaceState({ [ENTRY]: current.current }, "");
    const onPopState = (event: PopStateEvent) => {
      const goingTo = returning.current?.then ?? null;
      returning.current = null;
      if (!goingTo) onBrowserBack();
      const entry = readEntry(event.state) ?? FIRST_PLACE;
      const now = current.current;
      // One step back is the state's own: choosing another module or row
      // replaced what stood below, and the browser's older entry does not know.
      const next = goingTo ?? (entry.trail.length === now.trail.length - 1 ? goBack(now) : entry);
      window.history.replaceState({ [ENTRY]: next }, "");
      show(next);
    };
    window.addEventListener("popstate", onPopState);
    return () => window.removeEventListener("popstate", onPopState);
  }, [show, onBrowserBack]);

  const go = useCallback(
    (next: NavigationState) => {
      const now = current.current;
      if (next === now || returning.current) return;
      const steps = next.trail.length - now.trail.length;
      if (steps < 0) {
        const trip = { then: next };
        returning.current = trip;
        window.history.go(steps);
        window.setTimeout(() => {
          if (returning.current !== trip) return;
          returning.current = null;
          show(next);
        }, RETURN_LIMIT_MS);
        return;
      }
      if (steps === 0) window.history.replaceState({ [ENTRY]: next }, "");
      // A place that comes with its own way back needs an entry for each step of it.
      for (let below = now.trail.length + 1; below < next.trail.length; below += 1) {
        const step = { place: next.trail[below]!, trail: next.trail.slice(0, below) };
        window.history.pushState({ [ENTRY]: step }, "");
      }
      if (steps > 0) window.history.pushState({ [ENTRY]: next }, "");
      show(next);
    },
    [show],
  );

  return useMemo(
    () => ({
      state,
      open: (place, options) => go(openPlace(current.current, place, options)),
      back: () => go(goBack(current.current)),
      selectModule: (moduleId) => go(selectModule(current.current, moduleId)),
      goHome: (moduleId) => go(homeAt(moduleId)),
      go: (step) => go(step(current.current)),
    }),
    [state, go],
  );
}
