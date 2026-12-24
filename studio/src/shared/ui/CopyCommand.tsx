import { useEffect, useRef, useState, type RefObject } from "react";
import { settingsButtonClass } from "./SettingsPrimitives";

export const COPIED_FOR_MS = 2000;

const COPY = {
  button: "Copy",
  copied: "Copied",
  announced: "Command copied",
  failed: "Could not copy. Select the command and copy it.",
} as const;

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

/**
 * A setup command in code text with a Copy button. Commands are not secrets;
 * no T3 pairing link ever goes through here (D-58).
 */
export function CopyCommand({ command, label }: { command: string; label: string }) {
  const { state, textRef, copy } = useCopyText<HTMLElement>(command);

  return (
    <div className="mt-1">
      <div className="flex items-start gap-2">
        <code
          ref={textRef}
          className="min-w-0 flex-1 select-all break-all border border-pane-border bg-pane-bg px-2 py-1 font-mono text-xs text-text-primary"
        >
          {command}
        </code>
        <button
          type="button"
          aria-label={`${COPY.button}: ${label.replace(/:$/, "")}`}
          onClick={() => void copy()}
          className={settingsButtonClass("secondary", "shrink-0 py-0.5 text-xs")}
        >
          {state === "copied" ? COPY.copied : COPY.button}
        </button>
      </div>
      <span role="status" className="sr-only">
        {state === "copied" ? COPY.announced : ""}
      </span>
      {state === "failed" ? (
        <p role="alert" className="mt-1 text-xs text-lifecycle-danger">{COPY.failed}</p>
      ) : null}
    </div>
  );
}
