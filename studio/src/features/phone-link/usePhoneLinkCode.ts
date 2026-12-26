import { useCallback, useEffect, useRef, useState } from "react";
import type { PhoneLinkDevice, PhoneLinkRuntime } from "../../runtime";
import { secondsUntil } from "../../shared/utilities/codeCountdown";
import { loadPhoneLink } from "./phoneLinkStore";

/** How often a shown code looks for the phone that used it. */
export const CODE_CHECK_MS = 2000;
const CODE_LIFE_MS = 5 * 60_000;

/** Where the code stands. The code itself exists only here, in `shown`. */
export type CodePhase =
  | { readonly kind: "idle"; readonly closed: boolean }
  | { readonly kind: "making" }
  | {
    readonly kind: "shown";
    readonly code: string;
    readonly address: string;
    readonly expiresAt: number;
    /** The phones paired before this code was made. */
    readonly known: ReadonlySet<string>;
  }
  | { readonly kind: "paired"; readonly phone: PhoneLinkDevice }
  | { readonly kind: "expired" }
  | { readonly kind: "failed"; readonly message: string };

export function usePhoneLinkCode(runtime: PhoneLinkRuntime) {
  const [phase, setPhase] = useState<CodePhase>({ kind: "idle", closed: false });
  const [secondsLeft, setSecondsLeft] = useState(0);
  /** Each code gets a number, so an answer that arrives after Close is dropped. */
  const attempt = useRef(0);

  const create = useCallback(async () => {
    const started = ++attempt.current;
    setPhase({ kind: "making" });
    try {
      // Read first: a phone that used an earlier, closed code is not new.
      const before = await runtime.status();
      const made = await runtime.createCode();
      if (started !== attempt.current) return;
      const parsed = Date.parse(made.expiresAt);
      const expiresAt = Number.isNaN(parsed) ? Date.now() + CODE_LIFE_MS : parsed;
      setSecondsLeft(secondsUntil(expiresAt));
      setPhase({
        kind: "shown",
        code: made.code,
        address: made.address,
        expiresAt,
        known: new Set(before.devices.map((device) => device.id)),
      });
    } catch (error) {
      if (started !== attempt.current) return;
      setPhase({ kind: "failed", message: error instanceof Error ? error.message : String(error) });
    }
  }, [runtime]);

  const close = useCallback(() => {
    attempt.current += 1;
    setPhase({ kind: "idle", closed: true });
  }, []);

  useEffect(() => () => { attempt.current += 1; }, []);

  useEffect(() => {
    if (phase.kind !== "shown") return;
    const { expiresAt, known } = phase;
    let left = false;
    let timer: number;
    const look = async () => {
      // Read once more at the end: a phone may have paired in the last seconds.
      const over = Date.now() >= expiresAt;
      const status = await loadPhoneLink();
      if (left) return;
      const phone = status?.devices.find((device) => !known.has(device.id));
      if (phone) setPhase({ kind: "paired", phone });
      else if (over) setPhase({ kind: "expired" });
      else plan();
    };
    const plan = () => {
      timer = window.setTimeout(() => void look(), Math.min(CODE_CHECK_MS, Math.max(0, expiresAt - Date.now())));
    };
    plan();
    const tick = window.setInterval(() => setSecondsLeft(secondsUntil(expiresAt)), 1000);
    return () => {
      left = true;
      window.clearTimeout(timer);
      window.clearInterval(tick);
    };
  }, [phase]);

  return { phase, secondsLeft, create, close };
}
