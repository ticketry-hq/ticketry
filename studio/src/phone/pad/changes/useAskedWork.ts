import { useEffect, useRef, type RefObject } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { GitRequest } from "../data/changes/gitAction";
import { isUnderWay, type WorkState } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { usePanelState } from "../usePanelState";
import { useGitWork } from "./useGitWork";

/**
 * Work that a sheet asks for and waits for. A no asks again, in the same
 * sheet and from its Cancel. Anything else is told on the page behind.
 */
export function useAskedWork(ticketId: string, cancel: RefObject<HTMLElement>): {
  readonly busy: boolean;
  readonly refused: WorkState | null;
  ask(request: GitRequest): void;
} {
  const { git } = usePadData().changes;
  const { closeSheet } = usePhoneShell();
  const work = useGitWork(ticketId);
  const [asked, setAsked] = usePanelState("asked", false);
  const step = asked ? work?.step : undefined;
  const settled = step !== undefined && step !== "running" && step !== "refused";
  useEffect(() => {
    if (settled) closeSheet();
  }, [settled, closeSheet]);
  useEffect(() => {
    if (step === "refused") cancel.current?.focus();
  }, [step, cancel]);
  return {
    busy: asked && isUnderWay(work),
    refused: step === "refused" ? work : null,
    ask(request) {
      setAsked(true);
      git.start(request);
    },
  };
}

/** Whether something else stands here now than what the person first saw. Null while it is not known. */
export function useChangedWhileOpen(seen: string | null, about = ""): boolean {
  const first = useRef<{ about: string; seen: string } | null>(null);
  if (seen === null) return false;
  if (first.current?.about !== about) first.current = { about, seen };
  return first.current.seen !== seen;
}
