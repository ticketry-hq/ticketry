import { vi } from "vitest";

/** The browser parts the diff viewer needs and jsdom does not have. */
export function drawDiffsInTests() {
  CSSStyleSheet.prototype.replaceSync ??= () => undefined;
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
}
