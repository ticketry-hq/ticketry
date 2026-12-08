import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import type { PhoneOverview } from "../../runtime";
import { SETTINGS_FIELD_CLASS, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { CopyCommand } from "./CopyCommand";
import { PhoneBusyText, PhoneStatusText, type PhoneTone } from "./PhoneStatusMarks";
import { addressVerdictCopy, invalidAddressCopy, PHONE_COPY } from "./phonePairingCopy";
import { tailscaleSteps } from "./phoneRouteGuide";

const COPY = PHONE_COPY.route;

interface AddressRouteProps {
  readonly overview: PhoneOverview;
  readonly hostReady: boolean;
  /** A save or re-read is in flight: the address is being checked. */
  readonly checking: boolean;
  readonly saving: boolean;
  /** `invalidAddress.<why>` from the last save, shown under the field. */
  readonly invalidWhy: string | null;
  readonly onSave: (origin: string) => Promise<boolean>;
  readonly onCheckAgain: () => void;
  readonly onDraftEdited: (edited: boolean) => void;
}

function verdictTone(overview: PhoneOverview): PhoneTone {
  switch (overview.addressCheck?.verdict) {
    case "reaches":
      return "success";
    case "unreachable":
    case undefined:
      return "attention";
    default:
      return "danger";
  }
}

/** Tailscale or another address: the field, its check and the Serve steps. */
export function PhoneAddressRoute({
  overview,
  hostReady,
  checking,
  saving,
  invalidWhy,
  onSave,
  onCheckAgain,
  onDraftEdited,
}: AddressRouteProps) {
  const savedOrigin = overview.route.kind === "address" ? overview.route.origin : null;
  const [draft, setDraft] = useState(savedOrigin ?? "");
  const [stepsOpen, setStepsOpen] = useState<boolean | null>(null);
  const fieldRef = useRef<HTMLInputElement | null>(null);
  const fieldId = useId();
  const errorId = useId();
  const verdictId = useId();
  const edited = draft.trim() !== (savedOrigin ?? "");

  useEffect(() => setDraft(savedOrigin ?? ""), [savedOrigin]);
  useEffect(() => onDraftEdited(edited), [edited, onDraftEdited]);
  useEffect(() => {
    if (invalidWhy) fieldRef.current?.focus();
  }, [invalidWhy]);

  async function save(event: FormEvent): Promise<void> {
    event.preventDefault();
    if (saving || !draft.trim()) return;
    await onSave(draft.trim());
  }

  const verdict = overview.addressCheck;
  const reaches = verdict?.verdict === "reaches";
  const open = stepsOpen ?? !reaches;
  const steps = tailscaleSteps(overview.tailscale, savedOrigin, PHONE_COPY.tailscale, {
    alternateFirst: verdict?.verdict === "otherServer",
  });

  let verdictLine = null;
  if (savedOrigin && !edited && !overview.routeError) {
    if (!hostReady) {
      verdictLine = <PhoneStatusText tone="neutral">{COPY.savedNotChecked}</PhoneStatusText>;
    } else if (checking) {
      verdictLine = <PhoneBusyText busy>{COPY.checking}</PhoneBusyText>;
    } else {
      const text = verdict
        ? addressVerdictCopy(verdict, overview.phoneApp.protocol)
        : COPY.couldNotCheck;
      verdictLine = (
        <PhoneStatusText
          tone={verdictTone(overview)}
          action={reaches ? null : (
            <button type="button" onClick={onCheckAgain} className={settingsButtonClass("secondary", "py-0.5")}>
              {PHONE_COPY.checkAgain}
            </button>
          )}
        >
          {text}
          {reaches ? <> {COPY.reachesFollowUp}</> : null}
        </PhoneStatusText>
      );
    }
  }

  return (
    <div className="flex flex-col gap-3">
      {overview.routeError ? (
        <PhoneStatusText tone="attention" live={false}>{COPY.unreadable}</PhoneStatusText>
      ) : null}
      <form onSubmit={(event) => void save(event)} className="flex flex-col gap-1">
        <label htmlFor={fieldId} className="text-sm text-text-secondary">{COPY.field}</label>
        <div className="flex flex-wrap items-center gap-2">
          <input
            ref={fieldRef}
            id={fieldId}
            type="url"
            inputMode="url"
            autoComplete="off"
            spellCheck={false}
            value={draft}
            placeholder={COPY.placeholder}
            readOnly={saving}
            aria-invalid={invalidWhy ? true : undefined}
            aria-describedby={invalidWhy ? errorId : verdictLine ? verdictId : undefined}
            onChange={(event) => setDraft(event.target.value)}
            className={`${SETTINGS_FIELD_CLASS} w-[24rem] max-w-full`}
          />
          <button
            type="submit"
            disabled={saving || !draft.trim() || (!edited && !invalidWhy)}
            aria-busy={saving}
            className={settingsButtonClass("primary")}
          >
            {COPY.save}
          </button>
          <PhoneBusyText busy={saving}>{COPY.saving}</PhoneBusyText>
        </div>
        {invalidWhy ? (
          <PhoneStatusText id={errorId} tone="danger">{invalidAddressCopy(invalidWhy)}</PhoneStatusText>
        ) : null}
      </form>
      {verdictLine ? <div id={verdictId} tabIndex={-1} data-phone-verdict="">{verdictLine}</div> : null}
      <div>
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setStepsOpen(!open)}
          className="text-sm text-text-secondary underline underline-offset-2 hover:text-text-primary"
        >
          {open ? COPY.hideSteps : COPY.showSteps}
        </button>
        {open ? (
          <div className="mt-2">
            <p className="text-sm text-text-muted">{COPY.networkNote}</p>
            <ol className="mt-2 flex list-decimal flex-col gap-2 pl-5 text-sm text-text-primary">
              {steps.map((step) => (
                <li key={step.text}>
                  {step.text}
                  {step.command ? <CopyCommand command={step.command} label={step.text} /> : null}
                </li>
              ))}
            </ol>
          </div>
        ) : null}
      </div>
    </div>
  );
}
