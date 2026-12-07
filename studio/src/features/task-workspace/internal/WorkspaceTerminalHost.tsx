import { Suspense } from "react";
import type { ForegroundOwner } from "../../agents/terminal";
import { KeyChordHint } from "../../../shared/ui/KeyChordHint";
import { formatChordSymbols } from "../../../shared/navigation/chordLabel";
import { EDIT_VIEW_BODY_DISENGAGE_CHORD } from "../../../shared/navigation/bodyEngagement";
import { LazySelectedTicketTerminal } from "../terminals/selectedTicketTerminalLoader";

/**
 * The single terminal host. It stays mounted across tab changes (including
 * while the run's chat tab is shown) and is hidden with `invisible`
 * (visibility:hidden) rather than `hidden` (display:none) so fit() never
 * measures a zero-size container.
 */
export function WorkspaceTerminalHost({
  bucket,
  owner,
  shown,
  active,
  engaged,
  showZoneChrome,
  ringBox,
  canFocusTerminal,
  focusSignal,
  onNativeVisibilityPendingChange,
}: {
  bucket: string;
  owner: ForegroundOwner;
  /** The terminal tab is the selected tab. */
  shown: boolean;
  /** The selected terminal is on screen in the active workspace. */
  active: boolean;
  engaged: boolean;
  showZoneChrome: boolean;
  ringBox: string;
  canFocusTerminal: ((target?: HTMLElement | null) => boolean) | null;
  focusSignal: number;
  onNativeVisibilityPendingChange: (runId: string, pending: boolean) => void;
}) {
  return (
    <div
      data-testid="terminal-host-wrapper"
      className={
        shown
          ? "group absolute inset-0 flex flex-col"
          : "absolute inset-0 flex flex-col invisible pointer-events-none"
      }
    >
      <div className="relative min-h-0 flex-1">
        <Suspense fallback={null}>
          <LazySelectedTicketTerminal
            rendererOverlay={showZoneChrome && engaged ? (
              <div
                data-testid="terminal-mode-tag"
                className="pointer-events-none absolute left-0 top-5 z-50 flex items-center gap-2 border border-l-0 border-lifecycle-success/40 bg-pane-bg/90 px-3 py-1.5 text-sm shadow-sm"
              >
                <KeyChordHint
                  chord={formatChordSymbols(EDIT_VIEW_BODY_DISENGAGE_CHORD)}
                  label="Disengage Body"
                  tone="engaged"
                />
              </div>
            ) : undefined}
            canFocus={canFocusTerminal ?? undefined}
            bucket={bucket}
            owner={owner}
            active={active}
            focusSignal={focusSignal}
            onNativeVisibilityPendingChange={onNativeVisibilityPendingChange}
          />
        </Suspense>
      </div>
      {showZoneChrome && (
        <div
          aria-hidden="true"
          data-testid="terminal-mode-ring"
          data-terminal-mode={engaged ? "engaged" : "idle"}
          className={`pointer-events-none absolute ${ringBox} z-50 ${
            engaged
              ? "ring-2 ring-inset ring-lifecycle-success"
              : "opacity-0"
          }`}
        />
      )}
    </div>
  );
}
