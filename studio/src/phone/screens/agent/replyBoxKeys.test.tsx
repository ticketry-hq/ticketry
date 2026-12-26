import { fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { renderDemoPhone } from "../../demo/renderDemoPhone";

const IPAD = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", maxTouchPoints: 5 };
const IPHONE = { userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X)", maxTouchPoints: 5 };

beforeEach(() => localStorage.clear());
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.documentElement.classList.remove("keyboard-up");
});

function on({ userAgent, maxTouchPoints }: typeof IPAD, pointer: "fine" | "coarse"): void {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
  Object.defineProperty(navigator, "maxTouchPoints", { configurable: true, value: maxTouchPoints });
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query === "(pointer: fine)" && pointer === "fine", addEventListener() {}, removeEventListener() {},
  }));
}

/** Whether these keys sent what was typed. */
async function sends(keys: object): Promise<boolean> {
  const { mac, unmount } = renderDemoPhone({ screen: "agent", ticketId: "t-951" });
  const box = await screen.findByLabelText("Message Claude");
  fireEvent.change(box, { target: { value: "Go on" } });
  // An untouched key keeps its own meaning: a new line.
  const isOwnMeaning = fireEvent.keyDown(box, { key: "Enter", ...keys });
  const sent = (box as HTMLTextAreaElement).value === "";
  expect(sent).toBe(!isOwnMeaning);
  if (sent) await waitFor(() => expect(mac.calls.map(({ action }) => action)).toEqual(["reply"]));
  unmount();
  localStorage.clear();
  return sent;
}

it("sends with Return from an iPad's keyboard case, also without a trackpad", async () => {
  on(IPAD, "coarse");
  expect(await sends({})).toBe(true);
  expect(await sends({ shiftKey: true })).toBe(false);
});

it("adds a line with Return from the on-screen keyboard, also on an iPad with a trackpad", async () => {
  on(IPAD, "fine");
  document.documentElement.classList.add("keyboard-up");
  expect(await sends({})).toBe(false);
  expect(await sends({ metaKey: true })).toBe(true);
});

it("keeps the phone's rule elsewhere", async () => {
  on(IPHONE, "coarse");
  expect(await sends({})).toBe(false);
  expect(await sends({ metaKey: true })).toBe(true);
});
