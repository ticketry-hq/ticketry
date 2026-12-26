import { useEffect, useId, useRef } from "react";
import type { PhoneLinkRuntime } from "../../runtime";
import { SETTINGS_EYEBROW_CLASS, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { BusyText, StatusText } from "../../shared/ui/StatusText";
import { minutesLeftCopy } from "../../shared/utilities/codeCountdown";
import { PhoneCodeCard } from "./PhoneCodeCard";
import { pairedWithCopy, PHONE_LINK_COPY } from "./phoneLinkCopy";
import { usePhoneLinkCode } from "./usePhoneLinkCode";

const COPY = PHONE_LINK_COPY.add;

/** Add phone: the button, the code while it lasts, and how it ended. */
export function AddPhone({
  runtime,
  onPaired,
}: {
  runtime: PhoneLinkRuntime;
  onPaired: (deviceId: string) => void;
}) {
  const { phase, secondsLeft, create, close } = usePhoneLinkCode(runtime);
  const headingId = useId();
  const addButton = useRef<HTMLButtonElement | null>(null);
  const closeButton = useRef<HTMLButtonElement | null>(null);
  const outcome = useRef<HTMLDivElement | null>(null);

  // Focus follows the code, because each step removes the control before it.
  useEffect(() => {
    if (phase.kind === "shown") closeButton.current?.focus();
    else if (phase.kind === "paired") {
      onPaired(phase.phone.id);
      outcome.current?.focus();
    } else if (phase.kind === "expired" || (phase.kind === "idle" && phase.closed)) addButton.current?.focus();
  }, [phase, onPaired]);

  const making = phase.kind === "making";
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h3 id={headingId} className={SETTINGS_EYEBROW_CLASS}>{COPY.heading}</h3>
      {/* Whole minutes only, so a screen reader is not read every second. */}
      <span role="status" className="sr-only">
        {phase.kind === "shown" ? minutesLeftCopy(Math.ceil(secondsLeft / 60)) : ""}
      </span>
      {phase.kind === "shown" ? (
        <PhoneCodeCard
          code={phase.code}
          address={phase.address}
          secondsLeft={secondsLeft}
          closeRef={closeButton}
          onClose={close}
        />
      ) : (
        <>
          {phase.kind === "paired" ? (
            <div ref={outcome} tabIndex={-1} className="outline-none">
              <StatusText tone="success">{pairedWithCopy(phase.phone.name)}</StatusText>
            </div>
          ) : null}
          {phase.kind === "expired" ? <StatusText tone="neutral">{COPY.expired}</StatusText> : null}
          {phase.kind === "failed" ? <StatusText tone="danger">{COPY.failed} {phase.message}</StatusText> : null}
          <div className="flex flex-wrap items-center gap-3">
            <button
              ref={addButton}
              type="button"
              aria-disabled={making || undefined}
              onClick={() => { if (!making) void create(); }}
              className={settingsButtonClass("primary", making ? "cursor-not-allowed opacity-40" : "")}
            >
              {phase.kind === "expired" ? COPY.showNew : COPY.button}
            </button>
            <BusyText busy={making}>{COPY.making}</BusyText>
            {making ? null : <span className="text-sm text-text-muted">{COPY.helper}</span>}
          </div>
        </>
      )}
    </section>
  );
}
