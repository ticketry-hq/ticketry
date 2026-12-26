import { leadingRun, runningText, type ActiveTaskRun } from "./activeTaskRuns";
import { OUTLINED } from "./startStyles";

/** What the box becomes while an agent works on the ticket. */
export function RunningLine({ runs, onOpen, onStartAnother }: {
  readonly runs: readonly ActiveTaskRun[];
  readonly onOpen: (run: ActiveTaskRun) => void;
  /** Null once the box is open below. */
  readonly onStartAnother: (() => void) | null;
}) {
  const lead = leadingRun(runs)!;
  const { text, attention } = runningText(runs);
  return (
    <div className="flex flex-wrap items-center gap-2 border border-pane-border bg-pane-bg px-3 py-2">
      <span
        aria-hidden="true"
        className={`h-2 w-2 flex-none ${attention ? "bg-lifecycle-attention" : "bg-lifecycle-success"}`}
      />
      <span role="status" className="min-w-0 flex-1 basis-44 text-sm">
        <span className={`block truncate font-bold ${attention ? "text-lifecycle-attention" : "text-text-primary"}`}>{text}</span>
        {lead.macName ? <span className="block truncate text-xs text-text-muted">{lead.macName}</span> : null}
      </span>
      {onStartAnother ? (
        <button type="button" onClick={onStartAnother} className={OUTLINED}>Start another</button>
      ) : null}
      {lead.remote && !lead.chat ? null : (
        <button type="button" onClick={() => onOpen(lead)} className={OUTLINED}>
          {lead.chat ? "Open chat" : "Open terminal"}
        </button>
      )}
    </div>
  );
}
