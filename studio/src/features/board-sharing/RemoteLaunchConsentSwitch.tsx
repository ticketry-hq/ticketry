import { useId } from "react";

export function RemoteLaunchConsentSwitch({
  checked,
  disabled,
  busy = false,
  onChange,
}: {
  checked: boolean;
  disabled: boolean;
  busy?: boolean;
  onChange(checked: boolean): void;
}) {
  const hint = useId();
  return (
    <>
      <label className="flex items-center gap-2 text-sm text-text-primary">
        <input
          type="checkbox"
          role="switch"
          checked={checked}
          disabled={disabled}
          aria-disabled={busy || undefined}
          aria-describedby={hint}
          className="shrink-0 accent-focus-accent focus-visible:outline focus-visible:outline-focus-accent"
          onChange={(event) => { if (!busy) onChange(event.currentTarget.checked); }}
        />
        Accept launches from other machines
      </label>
      <p id={hint} className="text-sm text-text-muted">
        Let people on this board start new runs on this Mac.
      </p>
      {busy && <p role="status" className="text-sm text-text-muted">Saving…</p>}
    </>
  );
}
