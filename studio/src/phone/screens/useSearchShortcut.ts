import { useEffect, useRef } from "react";

/** Command-F, as in other iPad apps. A sheet keeps it to itself. */
export function useSearchShortcut(on: boolean, search: () => void): void {
  const latest = useRef(search);
  latest.current = search;
  useEffect(() => {
    if (!on) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "f" || !event.metaKey || event.shiftKey || event.altKey) return;
      if (event.defaultPrevented || document.querySelector(".phone [aria-modal=true]")) return;
      event.preventDefault();
      latest.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [on]);
}
