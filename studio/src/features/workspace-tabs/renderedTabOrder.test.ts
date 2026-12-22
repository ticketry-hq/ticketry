import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderedTabOrder, useRenderedTabOrder } from "./renderedTabOrder";
import type { WorkspaceTabIdentity } from "./types";

const BUCKET = "task-order";

function order(...chats: string[]): WorkspaceTabIdentity[] {
  return [{ kind: "details" }, ...chats.map((id) => ({ kind: "chat" as const, id }))];
}

describe("the published tab order", () => {
  it("is written once for an order rebuilt with the same tabs on each render", () => {
    const view = renderHook(({ tabs }) => useRenderedTabOrder(BUCKET, tabs), {
      initialProps: { tabs: order("chat-1") },
    });
    const published = renderedTabOrder(BUCKET);
    view.rerender({ tabs: order("chat-1") });
    view.rerender({ tabs: order("chat-1") });
    expect(renderedTabOrder(BUCKET)).toBe(published);
    view.unmount();
  });

  it("is written again when the tabs change, and dropped on unmount", () => {
    const view = renderHook(({ tabs }) => useRenderedTabOrder(BUCKET, tabs), {
      initialProps: { tabs: order("chat-1") },
    });
    view.rerender({ tabs: order("chat-1", "chat-2") });
    expect(renderedTabOrder(BUCKET)).toEqual(order("chat-1", "chat-2"));
    view.unmount();
    expect(renderedTabOrder(BUCKET)).toEqual([]);
  });
});
