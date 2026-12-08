import { useRef, useState } from "react";
import { PhoneAccessFailure, type ConnectGuide, type PhoneAccessRuntime, type PhoneDevice } from "../../runtime";
import { SETTINGS_EYEBROW_CLASS, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { ConfirmStrip } from "../../shared/ui/ConfirmStrip";
import { CopyCommand } from "./CopyCommand";
import { applyDevices, loadPhoneAccess, removeDevice } from "./phoneAccessStore";
import { PhoneStatusText } from "./PhoneStatusMarks";
import { PHONE_COPY, phoneFailureCopy } from "./phonePairingCopy";
import { pairedPhoneDates, pairedPhoneName } from "./pairedPhoneText";
import { connectDeviceCommand } from "./phoneRouteGuide";

const COPY = PHONE_COPY.devices;

type RowState =
  | { readonly kind: "confirm" | "revoking" }
  | { readonly kind: "failed"; readonly code: string };

interface PairedPhoneListProps {
  readonly runtime: PhoneAccessRuntime;
  readonly devices: readonly PhoneDevice[] | null;
  readonly devicesError: string | null;
  readonly connectGuide: ConnectGuide;
  /** A phone that just paired, highlighted for 3 s. */
  readonly highlightId: string | null;
}

/** Paired phones: one row per phone with an inline two-step Revoke. */
export function PairedPhoneList({ runtime, devices, devicesError, connectGuide, highlightId }: PairedPhoneListProps) {
  const [rows, setRows] = useState<Record<string, RowState>>({});
  const [outcome, setOutcome] = useState<string | null>(null);
  const listRef = useRef<HTMLUListElement | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);

  function setRow(sessionId: string, state: RowState | null): void {
    setRows((current) => {
      const next = { ...current };
      if (state) next[sessionId] = state;
      else delete next[sessionId];
      return next;
    });
  }

  function focusRevoke(sessionId: string): void {
    queueMicrotask(() => listRef.current
      ?.querySelector<HTMLButtonElement>(`[data-revoke="${CSS.escape(sessionId)}"]`)?.focus());
  }

  /** After a row leaves: the next row's Revoke, else the list heading. */
  function focusAfterRemoval(index: number): void {
    window.setTimeout(() => {
      const buttons = listRef.current?.querySelectorAll<HTMLButtonElement>("[data-revoke]") ?? [];
      const next = buttons[Math.min(index, buttons.length - 1)];
      (next ?? headingRef.current)?.focus();
    }, 0);
  }

  async function revoke(sessionId: string, index: number): Promise<void> {
    setRow(sessionId, { kind: "revoking" });
    setOutcome(null);
    try {
      const result = await runtime.revokeDevice(sessionId);
      if (result.devices) applyDevices(result.devices);
      else removeDevice(sessionId);
      setRow(sessionId, null);
      setOutcome(result.outcome === "revoked" ? COPY.revoked : COPY.alreadyRemoved);
      focusAfterRemoval(index);
    } catch (error) {
      setRow(sessionId, {
        kind: "failed",
        code: error instanceof PhoneAccessFailure ? error.code : "unreadable",
      });
    }
  }

  let body;
  if (devicesError) {
    body = (
      <PhoneStatusText
        tone="danger"
        action={(
          <button type="button" onClick={() => void loadPhoneAccess()} className={settingsButtonClass("secondary", "py-0.5")}>
            {PHONE_COPY.retry}
          </button>
        )}
      >
        {COPY.listFailed}
      </PhoneStatusText>
    );
  } else if (!devices || devices.length === 0) {
    body = <p className="text-sm text-text-muted">{COPY.empty}</p>;
  } else {
    body = (
      <ul ref={listRef} aria-labelledby="phone-devices-heading" className="flex flex-col border border-pane-border">
        {devices.map((device, index) => {
          const name = pairedPhoneName(device);
          const row = rows[device.sessionId];
          const highlighted = device.sessionId === highlightId;
          return (
            <li
              key={device.sessionId}
              className={`border-t border-pane-border px-3 py-2 first:border-t-0 hover:bg-pane-title ${
                highlighted ? "bg-lifecycle-success/10" : ""
              }`}
            >
              {row?.kind === "confirm" || row?.kind === "revoking" ? (
                <ConfirmStrip
                  question={COPY.revokeConfirm}
                  confirmLabel={COPY.revoke}
                  confirmAriaLabel={`${COPY.revoke} ${name}`}
                  busy={row.kind === "revoking"}
                  onConfirm={() => void revoke(device.sessionId, index)}
                  onKeep={() => {
                    setRow(device.sessionId, null);
                    focusRevoke(device.sessionId);
                  }}
                />
              ) : (
                <div className="flex flex-wrap items-center gap-3">
                  <div className="min-w-0 flex-1">
                    <p className="text-sm text-text-primary">{name}</p>
                    <p className="text-xs text-text-muted">{pairedPhoneDates(device)}</p>
                  </div>
                  <button
                    type="button"
                    data-revoke={device.sessionId}
                    aria-label={`${COPY.revoke} ${name}`}
                    onClick={() => setRow(device.sessionId, { kind: "confirm" })}
                    className={settingsButtonClass("danger", "py-0.5")}
                  >
                    {COPY.revoke}
                  </button>
                </div>
              )}
              {row?.kind === "failed" ? (
                <PhoneStatusText
                  tone="danger"
                  action={(
                    <span className="flex gap-2">
                      <button type="button" onClick={() => void revoke(device.sessionId, index)} className={settingsButtonClass("secondary", "py-0.5")}>
                        {PHONE_COPY.retry}
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setRow(device.sessionId, null);
                          focusRevoke(device.sessionId);
                        }}
                        className={settingsButtonClass("secondary", "py-0.5")}
                      >
                        {PHONE_COPY.connect.keep}
                      </button>
                    </span>
                  )}
                >
                  {COPY.revokeFailed} {phoneFailureCopy(row.code)}
                </PhoneStatusText>
              ) : null}
            </li>
          );
        })}
      </ul>
    );
  }

  return (
    <section aria-labelledby="phone-devices-heading" className="flex flex-col gap-3">
      <h3 id="phone-devices-heading" ref={headingRef} tabIndex={-1} className={`${SETTINGS_EYEBROW_CLASS} outline-none`}>
        {COPY.heading}
      </h3>
      <span role="status" className="sr-only">{outcome ?? ""}</span>
      {outcome ? <p aria-hidden="true" className="text-sm text-lifecycle-success">{outcome}</p> : null}
      {body}
      <div className="text-sm text-text-muted">
        {COPY.footnote}
        <CopyCommand command={connectDeviceCommand(connectGuide)} label={COPY.footnote} />
      </div>
    </section>
  );
}
