import { useEffect, useState } from "react";

/** Spinners wait this long, so a fast answer never flashes one. */
export const PHONE_SPINNER_DELAY_MS = 300;

/** True once `active` has lasted `delayMs`; false again as soon as it ends. */
export function useAfterDelay(active: boolean, delayMs = PHONE_SPINNER_DELAY_MS): boolean {
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!active) {
      setShown(false);
      return;
    }
    const timer = window.setTimeout(() => setShown(true), delayMs);
    return () => window.clearTimeout(timer);
  }, [active, delayMs]);
  return active && shown;
}
