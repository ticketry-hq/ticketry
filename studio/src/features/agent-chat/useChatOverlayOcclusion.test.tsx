import { act, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentChatViewsRuntime } from "../../runtime";
import { resetChatOverlayForTests, useChatOverlayOcclusion } from "./useChatOverlayOcclusion";

function Covered({ views }: { views: AgentChatViewsRuntime }) {
  const hostRef = useRef<HTMLDivElement>(null);
  const covered = useChatOverlayOcclusion({ hostRef, selected: true, views });
  return <div ref={hostRef} data-covered={covered} />;
}

async function flush() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("useChatOverlayOcclusion", () => {
  beforeEach(() => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      { left: 0, top: 0, right: 400, bottom: 300, width: 400, height: 300, x: 0, y: 0 } as DOMRect,
    );
  });

  afterEach(() => {
    resetChatOverlayForTests();
    vi.restoreAllMocks();
  });

  it("sends a close only after the host has applied the open before it", async () => {
    const finishes: Array<() => void> = [];
    const setOverlay = vi.fn(() => new Promise<void>((resolve) => {
      finishes.push(resolve);
    }));
    const views = { setOverlay } as unknown as AgentChatViewsRuntime;
    render(<Covered views={views} />);
    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    await act(async () => {
      document.body.append(menu);
    });
    await act(async () => {
      menu.remove();
    });
    await flush();
    expect(setOverlay.mock.calls).toEqual([[true]]);
    await act(async () => {
      finishes[0]();
    });
    await flush();
    expect(setOverlay.mock.calls).toEqual([[true], [false]]);
  });

  it("keeps sending after an update fails", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const setOverlay = vi.fn()
      .mockRejectedValueOnce(new Error("refused"))
      .mockResolvedValue(undefined);
    const views = { setOverlay } as unknown as AgentChatViewsRuntime;
    render(<Covered views={views} />);
    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    await act(async () => {
      document.body.append(menu);
    });
    await act(async () => {
      menu.remove();
    });
    await flush();
    expect(setOverlay.mock.calls).toEqual([[true], [false]]);
    expect(warn).toHaveBeenCalledWith("[agent-chat] overlay update failed", expect.any(Error));
  });
});
