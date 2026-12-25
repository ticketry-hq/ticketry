import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";

import type { DemoMac } from "../../../demo/demoMac";
import type { ChangesData, Checkout, CheckoutRef, Fresh } from "../../data/changes/changesData";
import { createGitWork } from "../../data/changes/gitWork";
import { demoDiff } from "./demoDiffs";
import { DEMO_STORY } from "./demoCheckouts";
import { DemoGit } from "./demoGit";

const gits = new WeakMap<DemoMac, DemoGit>();

/** The Git behind this demo Mac, for tests that ask what it was told. */
export function demoGitOf(mac: DemoMac): DemoGit {
  const git = gits.get(mac) ?? new DemoGit(mac);
  gits.set(mac, git);
  return git;
}

export function demoChangesData(mac: DemoMac): ChangesData {
  const demo = demoGitOf(mac);

  /** Reads as the paired Mac is read: again after a reconnect and on coming back. */
  function useFresh<T>(select: () => T, topic: string): Fresh<T> {
    const state = useSyncExternalStore(mac.subscribe, mac.read);
    const live = state.connection.state === "live";
    // eslint-disable-next-line react-hooks/exhaustive-deps
    const value = useMemo(select, [state, topic]);
    const [turn, setTurn] = useState(0);
    const subject = `${topic}|${turn}`;
    const [answered, setAnswered] = useState<string | null>(null);
    const again = useCallback(() => setTurn((before) => before + 1), []);
    useEffect(() => {
      setAnswered(null);
      if (!live) return;
      const timer = setTimeout(() => setAnswered(subject), mac.pace.answer);
      const onVisibility = () => document.visibilityState === "visible" && again();
      document.addEventListener("visibilitychange", onVisibility);
      return () => {
        clearTimeout(timer);
        document.removeEventListener("visibilitychange", onVisibility);
      };
    }, [again, live, subject]);
    return {
      read: demo.situation === "unreadable"
        ? { status: "failed", message: "Your Mac did not answer." }
        : { status: "ready", value },
      current: live && answered === subject,
      problem: null,
      again,
    };
  }

  const story = (ticketId: string): CheckoutRef => ({ moduleId: "re", ticketId });

  return {
    git: createGitWork({
      perform: (request, operationId) => demo.perform(request, operationId),
      remember: async () => undefined,
      check: (request) => demo.check(request),
      onChanged: () => mac.change({}),
    }),
    useCheckouts: (moduleId) => useFresh((): readonly Checkout[] => {
      const { worktree } = demo.read(story(DEMO_STORY));
      return moduleId === "re" && worktree.kind === "worktree"
        ? [{ ticketId: DEMO_STORY, name: "TKT-949 Add a searchable cookbook picker", branch: worktree.branch }]
        : [];
    }, moduleId),
    useChanges: (checkout, stamp) => useFresh(() => demo.read(checkout).changes, `${checkout.ticketId ?? checkout.moduleId}|${stamp}`),
    useWorktree: (ticketId, stamp) => useFresh(() => demo.read(story(ticketId)).worktree, `${ticketId}|${stamp}`),
    useDiff: (_, path, stamp) => useFresh(() => demoDiff(path), `${path}|${stamp}`),
    useMergePreview: (ticketId, destination, stamp) => useFresh(() => {
      const { preview } = demo.read(story(ticketId));
      return destination && destination !== preview.destination
        ? { ...preview, destination, folder: `/Users/sample/Projects/recipes-${destination}`, ready: true, reason: null, tryAnother: false, sourceCommit: "9d0e4f7c2ab8", destinationCommit: "77aa12bc34de", token: `preview-${destination}` }
        : preview;
    }, `${ticketId}|${destination}|${stamp}`),
    useConflict: (ticketId, stamp) => useFresh(() => demo.read(story(ticketId)).conflict, `${ticketId}|${stamp}`),
  };
}
