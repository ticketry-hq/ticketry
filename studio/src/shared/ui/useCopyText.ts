import { useEffect, useRef, useState, type RefObject } from "react";

const COPIED_FOR_MS = 2000;

/**
 * Copies text that is on screen. A refused clipboard write selects that text
 * instead, so the person can copy it by hand.
 */
export function useCopyText<T extends HTMLElement>(text: string): {
  readonly state: "idle" | "copied" | "failed";
  readonly textRef: RefObject<T>;
  readonly copy: () => Promise<void>;
} {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  const textRef = useRef<T>(null);

  useEffect(() => {
    if (state !== "copied") return;
    const timer = window.setTimeout(() => setState("idle"), COPIED_FOR_MS);
    return () => window.clearTimeout(timer);
  }, [state]);

  async function copy(): Promise<void> {
    try {
      if (!navigator.clipboard) throw new Error("no clipboard");
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      setState("failed");
      const node = textRef.current;
      const selection = window.getSelection();
      if (node && selection) {
        const range = document.createRange();
        range.selectNodeContents(node);
        selection.removeAllRanges();
        selection.addRange(range);
      }
    }
  }

  return { state, textRef, copy };
}
