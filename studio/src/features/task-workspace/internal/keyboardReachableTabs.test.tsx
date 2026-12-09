import { fireEvent, render, renderHook, screen } from "@testing-library/react";
import { createRef } from "react";
import { describe, expect, it, vi } from "vitest";
import type { DragSourceProps, DropTargetProps } from "../../../shared/dragDrop/useAxisDragAndDrop";
import { skipsKeyboardArrival } from "./keyboardReachableTabs";
import {
  routeTaskWorkspaceEditViewAction,
  routeTaskWorkspaceTabChord,
  useTaskWorkspaceTabNavigation,
  type TaskWorkspaceTabIdentity,
} from "./useTaskWorkspaceTabNavigation";
import { WorkspaceTab } from "./WorkspaceTab";

const details: TaskWorkspaceTabIdentity = { kind: "details" };
const terminal: TaskWorkspaceTabIdentity = { kind: "terminal", id: "session-1" };
const closingChat: TaskWorkspaceTabIdentity = { kind: "chat", id: "run-closing" };
const openChat: TaskWorkspaceTabIdentity = { kind: "chat", id: "run-open" };
const tabs = [details, terminal, closingChat, openChat];
const closing = { "run-closing": true } as const;

function mountNavigation(activeTab: TaskWorkspaceTabIdentity, highlightedTab: TaskWorkspaceTabIdentity) {
  const selectTab = vi.fn();
  const highlightTab = vi.fn();
  const diveTab = vi.fn();
  const view = renderHook(() =>
    useTaskWorkspaceTabNavigation({
      tabs,
      activeTab,
      highlightedTab,
      highlightTab,
      selectTab,
      diveTab,
      engageTab: vi.fn(),
      launcherTriggerRef: createRef<HTMLButtonElement>(),
      skips: (tab) => skipsKeyboardArrival(tab, closing),
    }),
  );
  return { selectTab, highlightTab, diveTab, unmount: view.unmount };
}

describe("a chat whose close is in flight, from the keyboard (CDN-3630)", () => {
  it("only closing chats are skipped", () => {
    expect(tabs.map((tab) => skipsKeyboardArrival(tab, closing))).toEqual([false, false, true, false]);
    expect(skipsKeyboardArrival(closingChat, {})).toBe(false);
  });

  it("Command-Left/Right step past it, even while the edit-view highlight rests on it", () => {
    const right = mountNavigation(terminal, closingChat);
    routeTaskWorkspaceTabChord("workspace-tab-next");
    expect(right.selectTab).toHaveBeenCalledWith(openChat);
    right.unmount();

    const left = mountNavigation(openChat, openChat);
    routeTaskWorkspaceTabChord("workspace-tab-previous");
    expect(left.selectTab).toHaveBeenCalledWith(terminal);
    left.unmount();
  });

  it("the edit-view arrows step past it and Enter does not dive into it", () => {
    const next = mountNavigation(terminal, terminal);
    routeTaskWorkspaceEditViewAction(new KeyboardEvent("keydown"), "highlight-next");
    expect(next.highlightTab).toHaveBeenCalledWith(openChat);
    next.unmount();

    const stranded = mountNavigation(terminal, closingChat);
    routeTaskWorkspaceEditViewAction(new KeyboardEvent("keydown"), "commit-highlight");
    expect(stranded.diveTab).not.toHaveBeenCalled();
    routeTaskWorkspaceEditViewAction(new KeyboardEvent("keydown"), "highlight-previous");
    expect(stranded.highlightTab).toHaveBeenCalledWith(terminal);
    stranded.unmount();
  });
});

function renderTab(closing: boolean, onClick = vi.fn()) {
  const dragSourceProps: DragSourceProps = { draggable: false, onDragStart: () => {}, onDragEnd: () => {} };
  const dropTargetProps: DropTargetProps = { ref: () => {}, onDragOver: () => {}, onDragLeave: () => {}, onDrop: () => {} };
  render(
    <WorkspaceTab
      label="Chat"
      accessibleName="Chat for Resize flicker"
      active={false}
      allowHoverEmphasis
      onClick={onClick}
      onClose={() => {}}
      closing={closing}
      dropIntent={null}
      registerRef={() => {}}
      dragSourceProps={dragSourceProps}
      dropTargetProps={dropTargetProps}
    />,
  );
  return screen.getByRole("tab", { name: "Chat for Resize flicker" });
}

describe("a closing tab under the pointer (CDN-3630)", () => {
  it("shows no pointer cursor or hover emphasis and ignores a click", () => {
    const onClick = vi.fn();
    const tab = renderTab(true, onClick);
    expect(tab.className).toContain("cursor-default");
    expect(tab.className).not.toContain("cursor-pointer");
    expect(tab.className).not.toContain("hover:bg-pane-title");
    fireEvent.click(tab);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("an open tab keeps its pointer and hover emphasis", () => {
    const tab = renderTab(false);
    expect(tab.className).toContain("cursor-pointer");
    expect(tab.className).toContain("hover:bg-pane-title");
  });
});
