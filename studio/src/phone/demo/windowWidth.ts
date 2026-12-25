import { act } from "@testing-library/react";
import { vi } from "vitest";

const listeners = new Set<() => void>();
let current = 390;

/** For tests: jsdom has no layout, so the window is as wide as this says. Undo it with `vi.unstubAllGlobals()`. */
export function setWindowWidth(width: number): void {
  current = width;
  vi.stubGlobal("matchMedia", (query: string) => {
    const from = Number(/min-width: (\d+)px/.exec(query)?.[1] ?? Infinity);
    return {
      media: query,
      get matches() { return current >= from; },
      addEventListener: (_: string, changed: () => void) => listeners.add(changed),
      removeEventListener: (_: string, changed: () => void) => listeners.delete(changed),
    };
  });
  act(() => listeners.forEach((changed) => changed()));
}

/** An iPad held sideways, and upright; and a narrow window beside another app. */
export const SIDEWAYS = 1194, UPRIGHT = 834, BESIDE = 390;
