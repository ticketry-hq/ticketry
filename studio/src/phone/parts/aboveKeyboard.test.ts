import { afterEach, describe, expect, it, vi } from "vitest";

import { stayAboveKeyboard } from "./aboveKeyboard";

function pageWith(viewport: Partial<VisualViewport>) {
  const visual = Object.assign(new EventTarget(), { scale: 1, height: 800, offsetTop: 0, ...viewport });
  const scrollTo = vi.fn();
  const page = { innerHeight: 800, scrollY: 0, document, visualViewport: visual, scrollTo } as unknown as Window;
  const change = (next: Partial<VisualViewport>) => {
    Object.assign(visual, next);
    visual.dispatchEvent(new Event("resize"));
  };
  return { page, change, scrollTo };
}

const height = () => document.documentElement.style.getPropertyValue("--visible-height");

describe("staying above the keyboard", () => {
  let stop = () => {};
  afterEach(() => stop());

  it("takes the height the keyboard leaves and gives it back", () => {
    const { page, change, scrollTo } = pageWith({});
    stop = stayAboveKeyboard(page);
    expect(height()).toBe("");
    change({ height: 460, offsetTop: 90 });
    expect(height()).toBe("460px");
    expect(document.documentElement).toHaveClass("keyboard-up");
    expect(scrollTo).toHaveBeenCalledWith(0, 0);
    change({ height: 800, offsetTop: 0 });
    expect(height()).toBe("");
    expect(document.documentElement).not.toHaveClass("keyboard-up");
  });

  it("leaves the app alone for a pinch, a browser's bars, or no visual viewport", () => {
    const { page, change } = pageWith({});
    stop = stayAboveKeyboard(page);
    change({ height: 400, scale: 2 });
    expect(height()).toBe("");
    change({ height: 740, scale: 1 });
    expect(height()).toBe("");
    stayAboveKeyboard({ visualViewport: null } as unknown as Window)();
  });
});
