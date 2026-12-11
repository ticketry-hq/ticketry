import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { dragEvent, dataTransfer } from "./moduleDragGestures";
import { fixture, mountStudio, workItem } from "./seam";

function storyRow(id: string): HTMLElement {
  const row = document.querySelector<HTMLElement>(`[data-task-id="${id}"]`);
  if (!row) throw new Error(`Story row ${id} is not rendered.`);
  return row;
}

function layoutStoryRows(ids: readonly string[]): void {
  ids.forEach((id, index) => {
    const top = index * 20;
    Object.defineProperty(storyDropTarget(id), "getBoundingClientRect", {
      configurable: true,
      value: () => ({
        top,
        bottom: top + 20,
        height: 20,
        left: 0,
        right: 200,
        width: 200,
      }),
    });
  });
}

function storyDropTarget(id: string): HTMLElement {
  const target = storyRow(id).parentElement?.parentElement;
  if (!(target instanceof HTMLElement)) {
    throw new Error(`Story drop target ${id} is not rendered.`);
  }
  return target;
}

describe("story list reorder acceptance", () => {
  it("[overhaul-181] reorders root tasks through GraphQL and retains expanded branches after cancellation and drop", async () => {
    const info = vi.spyOn(console, "info").mockImplementation(() => undefined);
    const http = fixture();
    const items = [
      workItem({ id: "story-a", name: "Story A", sequence_id: 1, rank: "a" }),
      workItem({ id: "story-b", name: "Story B", sequence_id: 2, rank: "b" }),
      workItem({ id: "story-c", name: "Story C", sequence_id: 3, rank: "c", sub_issues_count: 1 }),
    ];
    const child = workItem({
      id: "child-c",
      name: "Implementation child of C",
      sequence_id: 4,
      parent_id: "story-c",
    });
    http.tree("module-1", {
      rootIds: items.map((item) => item.id),
      children: {
        "story-a": [],
        "story-b": [],
        "story-c": [child.id],
        [child.id]: [],
      },
      order: [...items.map((item) => item.id), child.id],
    });
    http.workItems([...items, child]);
    mountStudio({ http });

    await screen.findByRole("treeitem", { name: /Story C/ });
    expect(
      Array.from(document.querySelectorAll<HTMLElement>("[data-task-id]"))
        .map((row) => row.dataset.taskId)
        .filter((id) => id?.startsWith("story-")),
    ).toEqual(["story-a", "story-b", "story-c"]);
    layoutStoryRows(items.map((item) => item.id));
    const source = storyRow("story-c");
    const target = storyDropTarget("story-a");
    fireEvent.click(within(source).getByRole("button", { name: "Expand subtasks" }));
    expect(await screen.findByRole("treeitem", { name: /Implementation child of C/ })).toBeVisible();
    expect(source).toHaveAttribute("aria-expanded", "true");

    const cancelledTransfer = dataTransfer();
    dragEvent(source, "dragstart", cancelledTransfer);
    expect(screen.queryByRole("treeitem", { name: /Implementation child of C/ })).toBeNull();
    dragEvent(target, "dragover", cancelledTransfer, { clientY: 2 });
    fireEvent.keyDown(window, { key: "Escape" });
    dragEvent(source, "dragend", cancelledTransfer);
    expect(await screen.findByRole("treeitem", { name: /Implementation child of C/ })).toBeVisible();
    expect(source).toHaveAttribute("aria-expanded", "true");
    expect(http.reorderBodies("story-c")).toEqual([]);

    const transfer = dataTransfer();
    dragEvent(source, "dragstart", transfer);
    expect(screen.queryByRole("treeitem", { name: /Implementation child of C/ })).toBeNull();
    dragEvent(target, "dragover", transfer, { clientY: 2 });
    dragEvent(target, "drop", transfer, { clientY: 2 });

    await expect(http.expectReorder("story-c", {
      before_id: null,
      after_id: "story-a",
    })).resolves.toBeUndefined();
    expect(info).toHaveBeenCalledWith(
      "[story-move]",
      "drop-resolved",
      expect.objectContaining({
        storyId: "story-c",
        beforeId: null,
        afterId: "story-a",
        requiresTransition: false,
      }),
    );
    await waitFor(() => expect(
      Array.from(document.querySelectorAll<HTMLElement>("[data-task-id]"))
        .map((row) => row.dataset.taskId)
        .filter((id) => id?.startsWith("story-")),
    ).toEqual(["story-c", "story-a", "story-b"]));
    expect(await screen.findByRole("treeitem", { name: /Implementation child of C/ })).toBeVisible();
    expect(storyRow("story-c")).toHaveAttribute("aria-expanded", "true");
  });

  it("[overhaul-182] orders equal ranks by story ID and reorders between the tied neighbors", async () => {
    const http = fixture();
    const items = [
      workItem({ id: "story-a", name: "Story A", sequence_id: 3, rank: "V" }),
      workItem({ id: "story-b", name: "Story B", sequence_id: 2, rank: "V" }),
      workItem({ id: "story-c", name: "Story C", sequence_id: 1, rank: "V" }),
    ];
    http.tree("module-1", {
      rootIds: items.map((item) => item.id),
      children: Object.fromEntries(items.map((item) => [item.id, []])),
      order: items.map((item) => item.id),
    });
    http.workItems(items);
    mountStudio({ http });

    await screen.findByRole("treeitem", { name: /Story C/ });
    const visibleIds = Array.from(
      document.querySelectorAll<HTMLElement>("[data-task-id]"),
    )
      .map((row) => row.dataset.taskId)
      .filter((id): id is string => Boolean(id?.startsWith("story-")));
    expect(visibleIds).toEqual(["story-a", "story-b", "story-c"]);
    layoutStoryRows(visibleIds);
    const transfer = dataTransfer();
    const source = storyRow("story-c");
    const target = storyDropTarget("story-b");

    dragEvent(source, "dragstart", transfer);
    dragEvent(target, "dragover", transfer, { clientY: 22 });
    dragEvent(target, "drop", transfer, { clientY: 22 });

    await waitFor(() => expect(http.reorderBodies("story-c")).toEqual([{
      before_id: "story-a",
      after_id: "story-b",
    }]));
    await waitFor(() => expect(
      Array.from(document.querySelectorAll<HTMLElement>("[data-task-id]"))
        .map((row) => row.dataset.taskId)
        .filter((id) => id?.startsWith("story-")),
    ).toEqual(["story-a", "story-c", "story-b"]));
  });
});
