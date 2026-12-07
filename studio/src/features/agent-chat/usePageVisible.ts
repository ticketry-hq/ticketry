import { useSyncExternalStore } from "react";

function subscribe(listener: () => void): () => void {
  document.addEventListener("visibilitychange", listener);
  window.addEventListener("pagehide", listener);
  window.addEventListener("pageshow", listener);
  return () => {
    document.removeEventListener("visibilitychange", listener);
    window.removeEventListener("pagehide", listener);
    window.removeEventListener("pageshow", listener);
  };
}

const visible = () => document.visibilityState !== "hidden";

/** False while the page is hidden; a hidden page deselects its chat. */
export function usePageVisible(): boolean {
  return useSyncExternalStore(subscribe, visible, () => true);
}
