import { useEffect, useMemo } from "react";

import { onlyHomesOf } from "./navigationStack";
import type { PhoneNavigation } from "./usePhoneNavigation";

/**
 * Shows All in place of a module that has no home here any more, on screen and
 * on the way back. `homes` null keeps every module's. Only the live board makes
 * that last: a saved one is older, and the module may be shown again by now.
 */
export function useShownHomes(
  navigation: PhoneNavigation,
  homes: ReadonlySet<string> | null,
  isLive: boolean,
): PhoneNavigation {
  const { state, go } = navigation;
  useEffect(() => {
    if (homes && isLive) go((now) => onlyHomesOf(homes, now));
  }, [homes, isLive, state, go]);
  return useMemo(
    () => (homes ? { ...navigation, state: onlyHomesOf(homes, state) } : navigation),
    [navigation, homes, state],
  );
}
