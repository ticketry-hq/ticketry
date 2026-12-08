import { useEffect, useRef, useState } from "react";
import type { ToastAction } from "./toastStore";

const ACTION_CLASS =
  "border border-pane-border px-1.5 text-xs text-text-secondary hover:border-focus-accent hover:text-focus-accent focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent";
const DANGER_CLASS =
  "border border-lifecycle-danger px-1.5 text-xs text-lifecycle-danger hover:bg-lifecycle-danger/10 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-accent";

/**
 * A toast's ways forward. Pressing one closes the toast and runs it; one
 * that cannot be undone first turns into its confirm button beside "Keep",
 * and the confirm button takes the keyboard. Escape or Keep goes back.
 */
export function ToastActions({
  actions,
  close,
}: {
  actions: readonly ToastAction[];
  close: () => void;
}) {
  const [confirming, setConfirming] = useState<ToastAction | null>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (confirming) confirmRef.current?.focus({ preventScroll: true });
  }, [confirming]);

  function take(action: ToastAction): void {
    close();
    action.run();
  }

  if (confirming?.confirm) {
    return (
      <div
        className="mt-1.5 flex flex-wrap gap-1.5"
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            setConfirming(null);
          }
        }}
      >
        <button
          ref={confirmRef}
          type="button"
          className={DANGER_CLASS}
          onClick={() => take(confirming)}
        >
          {confirming.confirm.label}
        </button>
        <button type="button" className={ACTION_CLASS} onClick={() => setConfirming(null)}>
          Keep
        </button>
      </div>
    );
  }

  return (
    <div className="mt-1.5 flex flex-wrap gap-1.5">
      {actions.map((action) => (
        <button
          key={action.label}
          type="button"
          className={ACTION_CLASS}
          onClick={() => (action.confirm ? setConfirming(action) : take(action))}
        >
          {action.label}
        </button>
      ))}
    </div>
  );
}
