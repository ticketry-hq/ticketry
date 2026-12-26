import { useId, useRef, useState, type ReactNode } from "react";
import { ConfirmStrip } from "./ConfirmStrip";
import { SETTINGS_EYEBROW_CLASS, settingsButtonClass } from "./SettingsPrimitives";
import { StatusText } from "./StatusText";

export interface PairedDeviceRow {
  readonly id: string;
  readonly name: string;
  /** The second line: when it paired and was last here. */
  readonly detail: string;
}

type RowState =
  | { readonly kind: "confirm" | "removing" }
  | { readonly kind: "failed"; readonly message: string };

interface PairedDeviceListProps {
  readonly heading: string;
  readonly devices: readonly PairedDeviceRow[];
  readonly empty: string;
  /** Shown in place of the list, when it could not be read. */
  readonly problem?: ReactNode;
  readonly removeLabel: string;
  readonly confirmQuestion: string;
  /**
   * Removes one device and answers the sentence to show. A refusal's message
   * is shown in the row, which stays.
   */
  readonly onRemove: (id: string) => Promise<string>;
  /** A device that just paired, highlighted while it is set. */
  readonly highlightId: string | null;
  readonly footnote?: ReactNode;
}

/** Paired devices: one row each, with an inline two-step removal. */
export function PairedDeviceList({
  heading,
  devices,
  empty,
  problem,
  removeLabel,
  confirmQuestion,
  onRemove,
  highlightId,
  footnote,
}: PairedDeviceListProps) {
  const [rows, setRows] = useState<Record<string, RowState>>({});
  const [outcome, setOutcome] = useState<string | null>(null);
  const listRef = useRef<HTMLUListElement | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);
  const headingId = useId();

  function setRow(id: string, state: RowState | null): void {
    setRows((current) => {
      const next = { ...current };
      if (state) next[id] = state;
      else delete next[id];
      return next;
    });
  }

  function keep(id: string): void {
    setRow(id, null);
    queueMicrotask(() => listRef.current
      ?.querySelector<HTMLButtonElement>(`[data-remove="${CSS.escape(id)}"]`)?.focus());
  }

  /** After a row leaves: the next row's button, else the list heading. */
  function focusAfterRemoval(index: number): void {
    window.setTimeout(() => {
      const buttons = listRef.current?.querySelectorAll<HTMLButtonElement>("[data-remove]") ?? [];
      const next = buttons[Math.min(index, buttons.length - 1)];
      (next ?? headingRef.current)?.focus();
    }, 0);
  }

  async function remove(id: string, index: number): Promise<void> {
    setRow(id, { kind: "removing" });
    setOutcome(null);
    try {
      const sentence = await onRemove(id);
      setRow(id, null);
      setOutcome(sentence);
      focusAfterRemoval(index);
    } catch (error) {
      setRow(id, { kind: "failed", message: error instanceof Error ? error.message : String(error) });
    }
  }

  let body = problem;
  if (!body && devices.length === 0) body = <p className="text-sm text-text-muted">{empty}</p>;
  body ??= (
    <ul ref={listRef} aria-labelledby={headingId} className="flex flex-col border border-pane-border">
      {devices.map((device, index) => {
        const row = rows[device.id];
        return (
          <li
            key={device.id}
            className={`border-t border-pane-border px-3 py-2 first:border-t-0 hover:bg-pane-title ${
              device.id === highlightId ? "bg-lifecycle-success/10" : ""
            }`}
          >
            {row?.kind === "confirm" || row?.kind === "removing" ? (
              <ConfirmStrip
                question={confirmQuestion}
                confirmLabel={removeLabel}
                confirmAriaLabel={`${removeLabel} ${device.name}`}
                busy={row.kind === "removing"}
                onConfirm={() => void remove(device.id, index)}
                onKeep={() => keep(device.id)}
              />
            ) : (
              <div className="flex flex-wrap items-center gap-3">
                <div className="min-w-0 flex-1">
                  <p className="text-sm text-text-primary">{device.name}</p>
                  <p className="text-xs text-text-muted">{device.detail}</p>
                </div>
                <button
                  type="button"
                  data-remove={device.id}
                  aria-label={`${removeLabel} ${device.name}`}
                  onClick={() => setRow(device.id, { kind: "confirm" })}
                  className={settingsButtonClass("danger", "py-0.5")}
                >
                  {removeLabel}
                </button>
              </div>
            )}
            {row?.kind === "failed" ? (
              <StatusText
                tone="danger"
                action={(
                  <span className="flex gap-2">
                    <button type="button" onClick={() => void remove(device.id, index)} className={settingsButtonClass("secondary", "py-0.5")}>
                      Retry
                    </button>
                    <button type="button" onClick={() => keep(device.id)} className={settingsButtonClass("secondary", "py-0.5")}>
                      Keep
                    </button>
                  </span>
                )}
              >
                {row.message}
              </StatusText>
            ) : null}
          </li>
        );
      })}
    </ul>
  );

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h3 id={headingId} ref={headingRef} tabIndex={-1} className={`${SETTINGS_EYEBROW_CLASS} outline-none`}>
        {heading}
      </h3>
      <span role="status" className="sr-only">{outcome ?? ""}</span>
      {outcome ? <p aria-hidden="true" className="text-sm text-lifecycle-success">{outcome}</p> : null}
      {body}
      {footnote}
    </section>
  );
}
