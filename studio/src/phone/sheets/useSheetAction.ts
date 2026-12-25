import { useCallback, useEffect, useRef, useState } from "react";

import type { ActionResult } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";

/**
 * One request made from inside a sheet. The sheet stays open while it runs and
 * when it fails, so the problem appears next to the button that caused it.
 * While busy, closing the sheet undoes nothing: its second button must not say
 * "Keep" or "Cancel" then.
 */
export function useSheetAction() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { sayProblem } = usePhoneShell();
  const latestSay = useRef(sayProblem);
  latestSay.current = sayProblem;
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  /** `about` names what failed when the person has closed the sheet meanwhile. */
  const run = useCallback(
    async <T>(
      about: string,
      request: Promise<ActionResult<T>>,
      done: (value: T, stillOpen: boolean) => void,
    ) => {
      setBusy(true);
      setProblem(null);
      const result = await request;
      if (result.ok) {
        done(result.value, mounted.current);
        return;
      }
      if (!mounted.current) {
        latestSay.current(`${about}: ${result.message}`);
        return;
      }
      setBusy(false);
      setProblem(result.message);
    },
    [],
  );
  /** For a sheet that stays open after it worked, to take the next request. */
  const goOn = useCallback(() => setBusy(false), []);
  return { busy, problem, run, goOn };
}
