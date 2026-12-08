import { useEffect, useId, useRef } from "react";
import type { PhoneAccessRuntime, PhoneDevice } from "../../runtime";
import { SETTINGS_EYEBROW_CLASS, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { PhoneBusyText, PhoneStatusText } from "./PhoneStatusMarks";
import { compatibilityCopy, expiresInCopy, PHONE_COPY, phoneFailureCopy } from "./phonePairingCopy";
import { usePhonePairingCode } from "./usePhonePairingCode";

const COPY = PHONE_COPY.pair;

interface PhonePairingCodeProps {
  readonly runtime: PhoneAccessRuntime;
  readonly routeRevision: number;
  /** Why the button cannot be pressed now, or null. */
  readonly blockedReason: string | null;
  readonly phoneApp: { readonly protocol: number; readonly checkedForServer: string };
  readonly onPaired: (devices: readonly PhoneDevice[]) => void;
  readonly onExpired: (devices: readonly PhoneDevice[]) => void;
  /** The final check failed: read the paired phones again. */
  readonly onUnconfirmed: () => void;
  readonly onAddressNotUsable: () => void;
}

/**
 * Pair a phone: the button, the QR with its countdown, and the outcome. The
 * QR is the only form the pairing link takes on the page: no link text and
 * no copy-link button (D-58). All logic is in usePhonePairingCode.
 */
export function PhonePairingCode({
  runtime,
  routeRevision,
  blockedReason,
  phoneApp,
  onPaired,
  onExpired,
  onUnconfirmed,
  onAddressNotUsable,
}: PhonePairingCodeProps) {
  const { phase, secondsLeft, announcement, create, cancel } = usePhonePairingCode({
    runtime,
    routeRevision,
    onPaired,
    onExpired,
    onUnconfirmed,
    onAddressNotUsable,
  });
  const reasonId = useId();
  const showButton = useRef<HTMLButtonElement | null>(null);
  const cancelButton = useRef<HTMLButtonElement | null>(null);
  const outcomeLine = useRef<HTMLDivElement | null>(null);
  const newCodeButton = useRef<HTMLButtonElement | null>(null);

  // Focus follows the code (state table, Pair rows).
  useEffect(() => {
    if (phase.kind === "shown") cancelButton.current?.focus();
    else if (phase.kind === "paired") outcomeLine.current?.focus();
    else if (phase.kind === "expired") newCodeButton.current?.focus();
    else if (phase.kind === "withdrawnElsewhere") showButton.current?.focus();
    else if (phase.kind === "idle" && phase.exit === "cancelled") showButton.current?.focus();
    else if (phase.kind === "idle" && phase.exit === "addressNotUsable") {
      document.querySelector<HTMLElement>("[data-phone-verdict]")?.focus();
    }
  }, [phase]);

  const blocked = blockedReason !== null && phase.kind !== "shown";
  const creating = phase.kind === "creating";
  const soon = phase.kind === "shown" && secondsLeft < 60;

  return (
    <section aria-labelledby="phone-pair-heading" className="flex flex-col gap-3">
      <h3 id="phone-pair-heading" className={SETTINGS_EYEBROW_CLASS}>{COPY.heading}</h3>
      <span role="status" aria-live="polite" className="sr-only">{announcement}</span>
      {phase.kind === "shown" ? (
        <div className="flex flex-col items-start gap-3">
          <div className="bg-white p-4">
            <img src={phase.qrImage} alt={COPY.alt} width={240} height={240} className="block size-[240px]" />
          </div>
          <p className="text-sm text-text-primary">{COPY.scan}</p>
          <p className={`text-sm tabular-nums ${soon ? "text-lifecycle-attention" : "text-text-secondary"}`}>
            {expiresInCopy(secondsLeft)}
            {soon ? <> · {COPY.expiresSoon}</> : null}
          </p>
          {phase.cannotConfirm ? (
            <PhoneStatusText tone="attention">{COPY.cannotConfirm}</PhoneStatusText>
          ) : null}
          <button ref={cancelButton} type="button" onClick={cancel} className={settingsButtonClass("secondary")}>
            {COPY.cancel}
          </button>
        </div>
      ) : (
        <>
          {phase.kind === "paired" ? (
            <div ref={outcomeLine} tabIndex={-1} className="outline-none">
              <PhoneStatusText tone="success">{COPY.paired}</PhoneStatusText>
            </div>
          ) : null}
          {phase.kind === "withdrawnElsewhere" ? (
            <PhoneStatusText tone="neutral">{COPY.withdrawnElsewhere}</PhoneStatusText>
          ) : null}
          {phase.kind === "failed" ? (
            <PhoneStatusText tone="danger">{phoneFailureCopy(phase.code)}</PhoneStatusText>
          ) : null}
          {phase.kind === "expired" ? (
            phase.unconfirmed ? (
              <PhoneStatusText tone="attention">{COPY.expiredUnconfirmed}</PhoneStatusText>
            ) : (
              <PhoneStatusText tone="neutral">{COPY.expired}</PhoneStatusText>
            )
          ) : null}
          <div className="flex flex-wrap items-center gap-3">
            <button
              ref={phase.kind === "expired" ? newCodeButton : showButton}
              type="button"
              aria-disabled={blocked || creating || undefined}
              aria-busy={creating || undefined}
              aria-describedby={blocked ? reasonId : undefined}
              onClick={() => {
                if (!blocked && !creating) create();
              }}
              className={settingsButtonClass(
                "primary",
                blocked || creating ? "cursor-not-allowed opacity-40" : "",
              )}
            >
              {phase.kind === "expired" ? COPY.showNew : phase.kind === "failed" ? COPY.tryAgain : COPY.show}
            </button>
            <PhoneBusyText busy={creating}>{COPY.making}</PhoneBusyText>
            {blocked ? (
              <span id={reasonId} className="text-sm text-text-muted">{blockedReason}</span>
            ) : null}
          </div>
          {blocked ? null : <p className="text-sm text-text-muted">{COPY.helper}</p>}
        </>
      )}
      <p className="text-xs text-text-muted">
        {compatibilityCopy(phoneApp.protocol, phoneApp.checkedForServer)}
      </p>
    </section>
  );
}
