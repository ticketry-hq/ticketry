import { useLayoutEffect, useRef, type FocusEvent } from "react";

export interface InstallFocusHandlers {
  readonly onFocus: (event: FocusEvent<HTMLElement>) => void;
  readonly onBlur: (event: FocusEvent<HTMLElement>) => void;
  /** Typing where focus was parked keeps it there (the composer's prompt). */
  readonly onKeyDown: () => void;
}

/**
 * Keeps the keyboard in a surface whose buttons come and go with the chat
 * host's state: the install panel, its host line, the composer note, a
 * hosted chat's body and the Phone panel's host block.
 *
 * When `stateKey` changes and the focused button went away, focus moves to
 * the state's main button if it has one, otherwise it is parked on
 * `fallback` (a focusable status line, or the composer's prompt). While it
 * is still parked there, the next state's main button (Retry, Reinstall)
 * takes it. Focus is moved only while it is inside the surface, and never
 * once the person has moved or typed: a parked focus they act on is theirs.
 * The handlers go on the surface's root element.
 */
export function useInstallFocus({
  stateKey,
  fallback,
  main,
}: {
  stateKey: string | null;
  fallback: () => HTMLElement | null;
  main?: () => HTMLElement | null;
}): InstallFocusHandlers {
  const inside = useRef(false);
  const parked = useRef(false);
  const previous = useRef(stateKey);
  const targets = useRef({ fallback, main });
  targets.current = { fallback, main };
  useLayoutEffect(() => {
    if (previous.current === stateKey) return;
    previous.current = stateKey;
    if (!inside.current) return;
    const active = document.activeElement;
    const lost = active === null || active === document.body;
    const stillParked = parked.current && active === targets.current.fallback();
    if (!lost && !stillParked) return;
    const next = targets.current.main?.() ?? null;
    if (next?.isConnected) {
      parked.current = false;
      next.focus();
      return;
    }
    if (!lost) return;
    const spot = targets.current.fallback();
    spot?.focus();
    parked.current = Boolean(spot) && document.activeElement === spot;
  }, [stateKey]);
  return {
    onFocus: (event) => {
      inside.current = true;
      if (event.target !== targets.current.fallback()) parked.current = false;
    },
    onBlur: (event) => {
      // A removed button blurs with no next target; that focus is still ours.
      const next = event.relatedTarget as Node | null;
      if (next && !event.currentTarget.contains(next)) inside.current = false;
    },
    onKeyDown: () => {
      parked.current = false;
    },
  };
}
