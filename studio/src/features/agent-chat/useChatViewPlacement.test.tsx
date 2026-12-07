import { act, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentChatViewsRuntime } from "../../runtime";
import { useChatViewPlacement } from "./useChatViewPlacement";
import { resetChatViewStateForTests } from "./useChatViewState";

function fakeViews(subscribed: Promise<() => void> = Promise.resolve(() => {})) {
  return {
    select: vi.fn(async () => {}),
    place: vi.fn(async () => {}),
    deselect: vi.fn(async () => {}),
    setOverlay: vi.fn(async () => {}),
    focus: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    subscribeState: vi.fn(() => subscribed),
  } satisfies AgentChatViewsRuntime;
}

function Placed({ selected, views }: { selected: boolean; views: AgentChatViewsRuntime }) {
  const hostRef = useRef<HTMLDivElement>(null);
  useChatViewPlacement({ runId: "run-1", selected, hostRef, views });
  return <div ref={hostRef} />;
}

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, "visibilityState", { configurable: true, value: state });
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

describe("useChatViewPlacement", () => {
  beforeEach(() => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      { left: 0, top: 0, right: 400, bottom: 300, width: 400, height: 300, x: 0, y: 0 } as DOMRect,
    );
  });

  afterEach(() => {
    resetChatViewStateForTests();
    setVisibility("visible");
    vi.restoreAllMocks();
  });

  it("never selects after its own deselect while the state listener is still registering", async () => {
    let finishSubscribing: (release: () => void) => void = () => {};
    const views = fakeViews(new Promise((resolve) => {
      finishSubscribing = resolve;
    }));
    const view = render(<Placed selected views={views} />);
    view.rerender(<Placed selected={false} views={views} />);
    expect(views.deselect).toHaveBeenCalledWith("run-1", 1);
    await act(async () => {
      finishSubscribing(() => {});
    });
    expect(views.select).not.toHaveBeenCalled();
    expect(views.place).not.toHaveBeenCalled();
  });

  it("does not place after cleanup when select resolves late", async () => {
    let finishSelect: () => void = () => {};
    const views = fakeViews();
    views.select.mockImplementationOnce(() => new Promise<void>((resolve) => {
      finishSelect = resolve;
    }));
    const view = render(<Placed selected views={views} />);
    await act(async () => {});
    expect(views.select).toHaveBeenCalledWith("run-1", 1);
    view.unmount();
    await act(async () => {
      finishSelect();
    });
    expect(views.place).not.toHaveBeenCalled();
  });

  it("deselects while the page is hidden and selects afresh when it shows", async () => {
    const views = fakeViews();
    render(<Placed selected views={views} />);
    await act(async () => {});
    expect(views.select).toHaveBeenCalledWith("run-1", 1);
    setVisibility("hidden");
    expect(views.deselect).toHaveBeenCalledWith("run-1", 1);
    setVisibility("visible");
    await act(async () => {});
    expect(views.select).toHaveBeenLastCalledWith("run-1", 2);
  });
});
