import { useEffect, useRef } from "react";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";

/**
 * An inline two-step confirm: the question, a danger action and Keep, with
 * focus on Keep. Escape keeps; `data-escape-local` stops Settings from
 * closing on that Escape.
 */
export function ConfirmStrip({
  question,
  confirmLabel,
  confirmAriaLabel,
  keepLabel = "Keep",
  busy = false,
  onConfirm,
  onKeep,
}: {
  question: string;
  confirmLabel: string;
  confirmAriaLabel?: string;
  keepLabel?: string;
  busy?: boolean;
  onConfirm: () => void;
  onKeep: () => void;
}) {
  const keepRef = useRef<HTMLButtonElement | null>(null);
  useEffect(() => keepRef.current?.focus(), []);

  return (
    <div
      data-escape-local=""
      aria-busy={busy}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        if (!busy) onKeep();
      }}
      className="flex flex-wrap items-center gap-2 border-l-2 border-l-lifecycle-danger bg-lifecycle-danger/10 px-3 py-2 text-sm text-text-primary"
    >
      <span className="min-w-0 flex-1">{question}</span>
      <button
        type="button"
        disabled={busy}
        aria-label={confirmAriaLabel}
        onClick={onConfirm}
        className={settingsButtonClass("danger-filled", "py-0.5")}
      >
        {confirmLabel}
      </button>
      <button
        ref={keepRef}
        type="button"
        disabled={busy}
        onClick={onKeep}
        className={settingsButtonClass("secondary", "py-0.5")}
      >
        {keepLabel}
      </button>
    </div>
  );
}
