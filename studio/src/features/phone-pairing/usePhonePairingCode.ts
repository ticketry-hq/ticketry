import { useCallback, useEffect, useRef, useState } from "react";
import {
  PhoneAccessFailure,
  type PhoneAccessRuntime,
  type PhoneDevice,
  type PhonePairingCheck,
} from "../../runtime";
import { usePageVisible } from "../agent-chat";
import { minutesLeftCopy } from "./phonePairingCopy";

export const PAIRING_CHECK_INTERVAL_MS = 4000;
export const PAIRING_CHECK_LIMIT = 80;
export const PAIRING_CHECK_FAILURES_SHOWN = 3;

/**
 * Where the code stands. The QR image and id exist only in `shown`, in this
 * hook's React state, and go with every exit (D-58, D-69). `idle` records how
 * the last code left, so the component can place focus.
 */
export type PairingPhase =
  | { readonly kind: "idle"; readonly exit: "cancelled" | "routeChanged" | "addressNotUsable" | null }
  | { readonly kind: "creating" }
  | {
    readonly kind: "shown";
    readonly id: string;
    readonly qrImage: string;
    readonly expiresAt: number;
    readonly cannotConfirm: boolean;
  }
  | { readonly kind: "paired" | "withdrawnElsewhere" }
  /**
   * `unconfirmed`: the final check failed, so a phone that paired in the last
   * seconds may be among the paired phones, which are read again.
   */
  | { readonly kind: "expired"; readonly unconfirmed?: true }
  | { readonly kind: "failed"; readonly code: string };

interface PairingOptions {
  readonly runtime: PhoneAccessRuntime;
  /** Bumped by every route save or mode switch: a shown code is withdrawn. */
  readonly routeRevision: number;
  readonly onPaired: (devices: readonly PhoneDevice[]) => void;
  readonly onExpired: (devices: readonly PhoneDevice[]) => void;
  /** The final check failed: read the paired phones again. */
  readonly onUnconfirmed: () => void;
  readonly onAddressNotUsable: () => void;
}

function secondsUntil(expiresAt: number): number {
  return Math.max(0, Math.ceil((expiresAt - Date.now()) / 1000));
}

function failureCode(error: unknown): string {
  return error instanceof PhoneAccessFailure ? error.code : "unreadable";
}

export function usePhonePairingCode({
  runtime,
  routeRevision,
  onPaired,
  onExpired,
  onUnconfirmed,
  onAddressNotUsable,
}: PairingOptions) {
  const [phase, setPhase] = useState<PairingPhase>({ kind: "idle", exit: null });
  const [secondsLeft, setSecondsLeft] = useState(0);
  const [announcement, setAnnouncement] = useState("");
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const visible = usePageVisible();
  const callbacks = useRef({ onPaired, onExpired, onUnconfirmed, onAddressNotUsable });
  callbacks.current = { onPaired, onExpired, onUnconfirmed, onAddressNotUsable };
  /** Each code (and each exit) gets a generation; stale answers are dropped. */
  const generation = useRef(0);
  const code = useRef<{ id: string; expiresAt: number } | null>(null);
  const counters = useRef({ checks: 0, failures: 0, inFlight: false, finalPending: false });
  const timer = useRef<number | null>(null);
  const visibleRef = useRef(visible);
  visibleRef.current = visible;

  const clearTimer = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);

  /** Leaves the shown code: withdraws it once, fire and forget. */
  const leave = useCallback((next: PairingPhase, withdraw: boolean) => {
    generation.current += 1;
    clearTimer();
    const shown = code.current;
    code.current = null;
    if (withdraw && shown) void runtime.withdrawPairing(shown.id).catch(() => {});
    setPhase(next);
  }, [clearTimer, runtime]);

  const settle = useCallback((result: PhonePairingCheck | null, final: boolean) => {
    if (result?.state === "paired") {
      callbacks.current.onPaired(result.devices);
      leave({ kind: "paired" }, false);
      return;
    }
    if (result?.state === "expired") {
      callbacks.current.onExpired(result.devices);
      leave({ kind: "expired" }, false);
      return;
    }
    if (final && result === null) {
      // The QR is gone either way; withdraw in case the link outlived the check.
      leave({ kind: "expired", unconfirmed: true }, true);
      callbacks.current.onUnconfirmed();
      return;
    }
    if (final && result?.state === "open") {
      // Still listed at its expiry (t3 filters by the millisecond): withdraw it.
      leave({ kind: "expired" }, true);
      return;
    }
    if (result?.state === "withdrawn") {
      // Gone before expiry by the desktop's clock, but at or after it by the
      // page's: the final check reads it as Expired.
      leave(final ? { kind: "expired" } : { kind: "withdrawnElsewhere" }, false);
      return;
    }
    const counts = counters.current;
    counts.failures = result ? 0 : counts.failures + 1;
    const cannotConfirm = counts.failures >= PAIRING_CHECK_FAILURES_SHOWN;
    setPhase((current) => (current.kind === "shown" && current.cannotConfirm !== cannotConfirm
      ? { ...current, cannotConfirm }
      : current));
  }, [leave]);

  // `runCheck` and `schedule` call each other; the ref breaks the cycle.
  const runCheckRef = useRef<(final: boolean) => void>(() => {});

  const schedule = useCallback(() => {
    clearTimer();
    const shown = code.current;
    if (!shown || !visibleRef.current) return;
    if (secondsUntil(shown.expiresAt) === 0) {
      runCheckRef.current(true);
      return;
    }
    if (counters.current.checks >= PAIRING_CHECK_LIMIT) return;
    timer.current = window.setTimeout(() => runCheckRef.current(false), PAIRING_CHECK_INTERVAL_MS);
  }, [clearTimer]);

  const runCheck = useCallback((final: boolean) => {
    const shown = code.current;
    const counts = counters.current;
    if (!shown) return;
    if (counts.inFlight) {
      counts.finalPending ||= final;
      return;
    }
    clearTimer();
    counts.inFlight = true;
    counts.checks += 1;
    const started = generation.current;
    const finish = (result: PhonePairingCheck | null) => {
      counts.inFlight = false;
      if (started !== generation.current) return;
      const finalNow = final || counts.finalPending;
      counts.finalPending = false;
      settle(result, finalNow);
      if (code.current) schedule();
    };
    runtime.checkPairing(shown.id).then(finish, () => finish(null));
  }, [clearTimer, runtime, schedule, settle]);
  runCheckRef.current = runCheck;

  const create = useCallback(() => {
    const previous = code.current;
    leave({ kind: "creating" }, false);
    if (previous) void runtime.withdrawPairing(previous.id).catch(() => {});
    const started = generation.current;
    runtime.createPairing().then(
      (pairing) => {
        if (started !== generation.current) {
          // Cancelled, unmounted or re-routed while minting: withdraw it unseen.
          void runtime.withdrawPairing(pairing.id).catch(() => {});
          return;
        }
        const parsed = Date.parse(pairing.expiresAt);
        const expiresAt = Number.isNaN(parsed) ? Date.now() + 5 * 60_000 : parsed;
        code.current = { id: pairing.id, expiresAt };
        counters.current = { checks: 0, failures: 0, inFlight: false, finalPending: false };
        setSecondsLeft(secondsUntil(expiresAt));
        setAnnouncement("Pairing code shown. It works once and expires in 5 minutes.");
        setPhase({ kind: "shown", id: pairing.id, qrImage: pairing.qrImage, expiresAt, cannotConfirm: false });
        schedule();
      },
      (error: unknown) => {
        if (started !== generation.current) return;
        const failure = failureCode(error);
        if (failure === "pairingCancelled") setPhase({ kind: "idle", exit: null });
        else if (failure === "addressNotUsable") {
          setPhase({ kind: "idle", exit: "addressNotUsable" });
          callbacks.current.onAddressNotUsable();
        } else setPhase({ kind: "failed", code: failure });
      },
    );
  }, [leave, runtime, schedule]);

  const cancel = useCallback(() => leave({ kind: "idle", exit: "cancelled" }, true), [leave]);

  // A route save or mode switch withdraws the shown code (and any in-flight create).
  const firstRevision = useRef(routeRevision);
  useEffect(() => {
    if (routeRevision === firstRevision.current) return;
    firstRevision.current = routeRevision;
    const current = phaseRef.current.kind;
    if (current === "shown" || current === "creating") {
      leave({ kind: "idle", exit: "routeChanged" }, true);
    }
  }, [leave, routeRevision]);

  // Countdown: a 1 s tick for the text; announcements at whole minutes only.
  const shownExpiry = phase.kind === "shown" ? phase.expiresAt : null;
  useEffect(() => {
    if (shownExpiry === null) return;
    let lastMinute = Math.ceil(secondsUntil(shownExpiry) / 60);
    const tick = window.setInterval(() => {
      const left = secondsUntil(shownExpiry);
      setSecondsLeft(left);
      const minute = Math.ceil(left / 60);
      if (minute < lastMinute && minute >= 1) setAnnouncement(minutesLeftCopy(minute));
      lastMinute = minute;
      if (left === 0 && visibleRef.current) runCheckRef.current(true);
    }, 1000);
    return () => window.clearInterval(tick);
  }, [shownExpiry]);

  // Checks pause while hidden; one check runs on return (the final one if expired).
  useEffect(() => {
    if (!code.current) return;
    if (!visible) {
      clearTimer();
      return;
    }
    runCheckRef.current(secondsUntil(code.current.expiresAt) === 0);
  }, [clearTimer, visible]);

  // Unmount (host left Ready, Settings closed, section changed) withdraws.
  useEffect(() => () => {
    generation.current += 1;
    clearTimer();
    const shown = code.current;
    code.current = null;
    if (shown) void runtime.withdrawPairing(shown.id).catch(() => {});
  }, [clearTimer, runtime]);

  return { phase, secondsLeft, announcement, create, cancel };
}
