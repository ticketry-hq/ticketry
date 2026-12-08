import type { ReactNode } from "react";
import type { ChosenRunHost } from "../terminal";
import { RunHostMenu } from "./RunHostMenu";
import type { RunHostOverride } from "./runHostOverrideModel";

const MAIN_CLASS =
  "inline-flex h-full items-center gap-2 px-2.5 text-sm text-text-primary outline-none hover:bg-pane-title active:bg-pane-border focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-accent aria-disabled:cursor-wait aria-disabled:opacity-60 aria-disabled:hover:bg-transparent";

export interface RunSplitButtonProps {
  /** Accessible name of the main part ('Run item', 'Run now'). */
  readonly name: string;
  readonly pending: boolean;
  /** The main part: launch with no host, so Rust resolves the default. */
  readonly onRun: () => void;
  /** A menu choice: launch with that host. */
  readonly onChoose: (host: ChosenRunHost) => void;
  readonly override: RunHostOverride;
  readonly describedBy?: string;
  readonly children: ReactNode;
}

/**
 * Run item and Run now: a main part and, on desktop with a chat host
 * installed, a caret with the host menu, divided by a 1px rule. While a
 * launch is in flight both parts are aria-disabled (still focusable) and the
 * menu is closed. Without the override it is a plain button in the same frame.
 */
export function RunSplitButton({
  name,
  pending,
  onRun,
  onChoose,
  override,
  describedBy,
  children,
}: RunSplitButtonProps) {
  return (
    <span
      className="inline-flex h-7 flex-none items-stretch border border-focus-accent"
      data-run-split={override.offered ? "split" : "plain"}
    >
      <button
        type="button"
        aria-label={name}
        title={name}
        aria-busy={pending}
        aria-disabled={pending || undefined}
        aria-describedby={describedBy}
        onClick={() => {
          if (!pending) onRun();
        }}
        className={MAIN_CLASS}
      >
        {children}
      </button>
      {override.offered ? (
        <>
          <span aria-hidden="true" className="w-px bg-focus-accent/60" />
          <RunHostMenu
            defaultHost={override.defaultHost}
            chatNote={override.chatNote}
            onChoose={onChoose}
            pending={pending}
            label={name}
          />
        </>
      ) : null}
    </span>
  );
}
