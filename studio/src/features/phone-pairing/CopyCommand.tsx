import { useEffect, useRef, useState } from "react";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { PHONE_COPY } from "./phonePairingCopy";

export const COPIED_FOR_MS = 2000;

/**
 * A setup command in code text with a Copy button. Commands are not secrets;
 * no pairing link ever goes through here (D-58). A refused clipboard write
 * selects the text so the person can copy it by hand.
 */
export function CopyCommand({ command, label }: { command: string; label: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  const codeRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (state !== "copied") return;
    const timer = window.setTimeout(() => setState("idle"), COPIED_FOR_MS);
    return () => window.clearTimeout(timer);
  }, [state]);

  async function copy(): Promise<void> {
    try {
      if (!navigator.clipboard) throw new Error("no clipboard");
      await navigator.clipboard.writeText(command);
      setState("copied");
    } catch {
      setState("failed");
      const node = codeRef.current;
      const selection = window.getSelection();
      if (node && selection) {
        const range = document.createRange();
        range.selectNodeContents(node);
        selection.removeAllRanges();
        selection.addRange(range);
      }
    }
  }

  return (
    <div className="mt-1">
      <div className="flex items-start gap-2">
        <code
          ref={codeRef}
          className="min-w-0 flex-1 select-all break-all border border-pane-border bg-pane-bg px-2 py-1 font-mono text-xs text-text-primary"
        >
          {command}
        </code>
        <button
          type="button"
          aria-label={`${PHONE_COPY.copy.button}: ${label.replace(/:$/, "")}`}
          onClick={() => void copy()}
          className={settingsButtonClass("secondary", "shrink-0 py-0.5 text-xs")}
        >
          {state === "copied" ? PHONE_COPY.copy.copied : PHONE_COPY.copy.button}
        </button>
      </div>
      <span role="status" className="sr-only">
        {state === "copied" ? PHONE_COPY.copy.announced : ""}
      </span>
      {state === "failed" ? (
        <p role="alert" className="mt-1 text-xs text-lifecycle-danger">{PHONE_COPY.copy.failed}</p>
      ) : null}
    </div>
  );
}
