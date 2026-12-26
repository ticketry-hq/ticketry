import { settingsButtonClass } from "./SettingsPrimitives";
import { useCopyText } from "./useCopyText";

const COPY = {
  button: "Copy",
  copied: "Copied",
  announced: "Command copied",
  failed: "Could not copy. Select the command and copy it.",
} as const;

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
