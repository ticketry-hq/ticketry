import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { createChangeSignal } from "../../../data/live/changeSignal";
import type { DemoMac } from "../../../demo/demoMac";
import type { ChangesData, Checkout, CheckoutRef, Fresh } from "../../data/changes/changesData";
import { createGitWork } from "../../data/changes/gitWork";
import { demoDiff } from "./demoDiffs";
import { DEMO_STORY } from "./demoCheckouts";
import { DemoGit, type DemoReading } from "./demoGit";

const gits = new WeakMap<DemoMac, DemoGit>();

/** The Git behind this demo Mac, for tests that ask what it was told. */
export function demoGitOf(mac: DemoMac): DemoGit {
  const git = gits.get(mac) ?? new DemoGit(mac);
  gits.set(mac, git);
  return git;
}

export function demoChangesData(mac: DemoMac): ChangesData {
  const demo = demoGitOf(mac);

  const acted = createChangeSignal();

  /** Reads as the paired Mac is read: again after a reconnect and on coming back. */
  function useFresh<T>(kind: DemoReading, select: () => T, topic: string, missing: string | null = null): Fresh<T> {
    const state = useSyncExternalStore(mac.subscribe, mac.read);
    const live = state.connection.state === "live";
    /** The Mac's Git says nothing when it changes, so what is shown is from the last reading. */
    const [readings, setReadings] = useState(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
    const value = useMemo(select, [state, topic, readings]);
    const [turn, setTurn] = useState(0);
    const subject = `${topic}|${turn}`;
    const [answered, setAnswered] = useState<{ subject: string; topic: string; problem: string | null } | null>(null);
    /** What was read at least once. Until something fails, the demo has everything at once. */
    const [known, setKnown] = useState<string | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    const problem = () => (demo.situation === "unreadable" || demo.unreadable.has(kind) ? "Your Mac did not answer." : missing);
    const latest = useRef(problem);
    latest.current = problem;
    const isReading = useRef(false);
    const readNow = useCallback(() => setTurn((before) => before + 1), []);
    useEffect(() => {
      setAnswered(null);
      isReading.current = live;
      if (!live) return;
      const timer = setTimeout(() => {
        isReading.current = false;
        const reason = latest.current();
        setAnswered({ subject, topic, problem: reason });
        if (reason) setFailed(topic);
        else setKnown(topic);
        setReadings((before) => before + 1);
      }, mac.pace.answer);
      const onVisibility = () => document.visibilityState === "visible" && readNow();
      document.addEventListener("visibilitychange", onVisibility);
      const stopListening = acted.on(kind, readNow);
      return () => {
        clearTimeout(timer);
        stopListening();
        document.removeEventListener("visibilitychange", onVisibility);
      };
    }, [readNow, live, subject, topic, kind]);
    const said = answered?.subject === subject ? answered : null;
    const isKnown = known === topic || (failed !== topic && !problem());
    return {
      read: isKnown
        ? { status: "ready", value }
        : said?.problem ? { status: "failed", message: said.problem } : { status: "loading" },
      current: live && !!said && !said.problem,
      problem: said?.problem ?? null,
      again: useCallback(() => {
        if (!isReading.current) readNow();
      }, [readNow]),
    };
  }

  const story = (ticketId: string): CheckoutRef => ({ moduleId: "re", ticketId });

  return {
    refresh: () => acted.emitAll(),
    git: createGitWork({
      perform: (request, operationId) => demo.perform(request, operationId),
      remember: async () => undefined,
      check: (request) => demo.check(request),
      onChanged: () => mac.change({}),
    }),
    useCheckouts: (moduleId) => useFresh("checkouts", (): readonly Checkout[] => {
      const { worktree } = demo.read(story(DEMO_STORY));
      return moduleId === "re" && worktree.kind === "worktree"
        ? [{ ticketId: DEMO_STORY, name: "TKT-949 Add a searchable cookbook picker", branch: worktree.branch }]
        : [];
    }, moduleId),
    useChanges: (checkout, stamp) => useFresh("changes", () => demo.read(checkout).changes, `${checkout.ticketId ?? checkout.moduleId}|${stamp}`),
    useWorktree: (ticketId, stamp) => useFresh("worktree", () => demo.read(story(ticketId)).worktree, `${ticketId}|${stamp}`),
    useDiff: (checkout, path, stamp) => useFresh(
      "diff",
      () => demoDiff(path),
      `${checkout.ticketId ?? checkout.moduleId}|${path}|${stamp}`,
      demo.read(checkout).changes.files.some((file) => file.path === path) ? null : "It is not among the changed files.",
    ),
    useMergePreview: (ticketId, destination, stamp) => useFresh("preview", () => {
      const { preview } = demo.read(story(ticketId));
      return destination && destination !== preview.destination
        ? { ...preview, destination, folder: `/Users/sample/Projects/recipes-${destination}`, ready: true, reason: null, tryAnother: false, sourceCommit: "9d0e4f7c2ab8", destinationCommit: "77aa12bc34de", token: `preview-${destination}` }
        : preview;
    }, `${ticketId}|${destination}|${stamp}`),
    useConflict: (ticketId, stamp) => useFresh("conflict", () => demo.read(story(ticketId)).conflict, `${ticketId}|${stamp}`),
  };
}
