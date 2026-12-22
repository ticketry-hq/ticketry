import { fireEvent, screen, within } from "@testing-library/react";

/**
 * Drives the workspace tab strip's HTML5 drag and drop in jsdom: the tabs are
 * laid out 100px apart, a drag starts on one tab and hovers the near or far
 * edge of another, and the drop lands there.
 */

export function visibleTabNames(): string[] {
  return within(screen.getByTestId("workspace-tabs"))
    .getAllByRole("tab")
    .map((tab) => tab.getAttribute("aria-label") ?? "");
}

export function workspaceTab(name: string): HTMLElement {
  return screen.getByRole("tab", { name });
}

function dataTransfer(): DataTransfer {
  const values = new Map<string, string>();
  return {
    dropEffect: "none",
    effectAllowed: "none",
    files: [] as unknown as FileList,
    items: [] as unknown as DataTransferItemList,
    get types() { return [...values.keys()]; },
    clearData: (type?: string) => type ? values.delete(type) : values.clear(),
    getData: (type: string) => values.get(type) ?? "",
    setData: (type: string, value: string) => values.set(type, value),
    setDragImage: () => undefined,
  };
}

export function dispatchDrag(
  target: Element,
  type: string,
  transfer: DataTransfer,
  clientX = 0,
): void {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperties(event, {
    dataTransfer: { value: transfer },
    clientX: { value: clientX },
  });
  fireEvent(target, event);
}

export function beginDrag(
  sourceName: string,
  targetName: string,
  intent: "near" | "far",
): DataTransfer {
  const tabs = within(screen.getByTestId("workspace-tabs")).getAllByRole("tab");
  tabs.forEach((element, index) => {
    const left = index * 100;
    Object.defineProperty(element, "getBoundingClientRect", {
      configurable: true,
      value: () => ({
        top: 0,
        bottom: 28,
        height: 28,
        left,
        right: left + 100,
        width: 100,
      }),
    });
  });
  const source = workspaceTab(sourceName);
  const target = workspaceTab(targetName);
  const rect = target.getBoundingClientRect();
  const clientX = intent === "near" ? rect.left + 2 : rect.right - 2;
  const transfer = dataTransfer();
  dispatchDrag(source, "dragstart", transfer);
  dispatchDrag(target, "dragover", transfer, clientX);
  return transfer;
}

export function dropOn(targetName: string, transfer: DataTransfer): void {
  dispatchDrag(workspaceTab(targetName), "drop", transfer);
}
