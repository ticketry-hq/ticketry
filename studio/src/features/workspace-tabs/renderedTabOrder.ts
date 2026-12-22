import { useEffect, useMemo } from "react";

import { createApolloStore } from "../../shared/apollo/localState";
import type { WorkspaceTabIdentity } from "./types";

interface PublishedOrder {
  /** Which mount wrote the order, so an older mount's cleanup leaves a newer one. */
  readonly publisher: string;
  readonly tabs: readonly WorkspaceTabIdentity[];
}

interface RenderedTabOrders {
  readonly orders: Readonly<Record<string, PublishedOrder>>;
}

/**
 * The tab order each mounted workspace shows, by bucket. `useTaskWorkspace`
 * derives the order from documents, terminals, chats and the saved order and
 * publishes it from an effect whenever it changes, dropping it when the
 * workspace unmounts. A close reached from the keyboard (page Command-W, the
 * `q` alias, or Command-W inside a native chat view) reads it here to choose
 * the tab that takes over the selection. It is client-only presentation held
 * in the Apollo cache like other local state, never server data.
 */
const useRenderedTabOrders = createApolloStore<RenderedTabOrders>(
  "rendered-tab-order",
  () => ({ orders: {} }),
);

let publishers = 0;

export function publishRenderedTabOrder(
  bucket: string,
  tabs: readonly WorkspaceTabIdentity[],
): () => void {
  publishers += 1;
  const publisher = String(publishers);
  useRenderedTabOrders.setState((state) => ({
    orders: { ...state.orders, [bucket]: { publisher, tabs: [...tabs] } },
  }));
  return () => {
    const { orders } = useRenderedTabOrders.getState();
    if (orders[bucket]?.publisher !== publisher) return;
    const { [bucket]: _dropped, ...rest } = orders;
    useRenderedTabOrders.setState({ orders: rest });
  };
}

/** One string per order, so an equal order built afresh reads as unchanged. */
function tabOrderKey(tabs: readonly WorkspaceTabIdentity[]): string {
  return tabs.map((tab) => ("id" in tab ? `${tab.kind}:${tab.id}` : tab.kind)).join("\n");
}

/**
 * Publishes `useTaskWorkspace`'s order for `bucket` while it is mounted. The
 * workspace builds its order afresh on every render, so the order is written
 * only when its content (or the bucket) changes, not on each render.
 */
export function useRenderedTabOrder(
  bucket: string | null,
  tabs: readonly WorkspaceTabIdentity[],
): void {
  const key = tabOrderKey(tabs);
  // Keyed on the content: a new array with the same tabs keeps the old one.
  const order = useMemo(() => tabs, [key]);
  useEffect(
    () => (bucket ? publishRenderedTabOrder(bucket, order) : undefined),
    [bucket, order],
  );
}

export function renderedTabOrder(bucket: string): readonly WorkspaceTabIdentity[] {
  return useRenderedTabOrders.getState().orders[bucket]?.tabs ?? [];
}

/**
 * Whether `bucket`'s strip shows `tab`. A workspace with no published order
 * (no strip mounted) gives null: the caller cannot tell and keeps the stored
 * selection.
 */
export function rendersTab(bucket: string, tab: WorkspaceTabIdentity & { id: string }): boolean | null {
  const order = useRenderedTabOrders.getState().orders[bucket]?.tabs;
  if (!order) return null;
  return order.some((shown) => shown.kind === tab.kind && "id" in shown && shown.id === tab.id);
}

/**
 * The run tab (terminal or chat) that takes over when `closing` closes: the
 * next one at the same position, else the previous one, else none (Details).
 * Documents, Details and Changes never take over, as after a terminal closes.
 */
export function neighbourRunTab(
  tabs: readonly WorkspaceTabIdentity[],
  closing: WorkspaceTabIdentity & { id: string },
): (WorkspaceTabIdentity & { kind: "terminal" | "chat" }) | null {
  const runTabs = tabs.filter(
    (tab): tab is WorkspaceTabIdentity & { kind: "terminal" | "chat" } =>
      tab.kind === "terminal" || tab.kind === "chat",
  );
  const index = runTabs.findIndex(
    (tab) => tab.kind === closing.kind && tab.id === closing.id,
  );
  if (index < 0) return null;
  return runTabs[index + 1] ?? runTabs[index - 1] ?? null;
}
