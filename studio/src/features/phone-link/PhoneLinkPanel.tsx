import { useCallback, useEffect, useId, useState } from "react";
import type { PhoneLinkRuntime, PhoneLinkStatus } from "../../runtime";
import { PairedDeviceList } from "../../shared/ui/PairedDeviceList";
import {
  SETTINGS_SECTION_HEADING_CLASS,
  SETTINGS_SWITCH_CLASS,
  settingsButtonClass,
} from "../../shared/ui/SettingsPrimitives";
import { BusyText, StatusText } from "../../shared/ui/StatusText";
import { AddPhone } from "./AddPhone";
import { deviceDetail, PHONE_LINK_COPY } from "./phoneLinkCopy";
import {
  loadPhoneLink,
  phoneLinkRuntime,
  removePhone,
  setPhoneLinkEnabled,
  usePhoneLink,
} from "./phoneLinkStore";

const COPY = PHONE_LINK_COPY;
export const PAIRED_HIGHLIGHT_MS = 3000;

/**
 * Ticketry's own phone app, above the T3 Code app's pairing. Nothing in
 * browser development, which has no desktop to set up.
 */
export function PhoneLinkPanel({ t3SectionBelow }: { t3SectionBelow: boolean }) {
  const runtime = phoneLinkRuntime();
  const headingId = useId();
  if (!runtime) return null;
  return (
    <section
      aria-labelledby={headingId}
      className="mb-6 flex max-w-3xl flex-col gap-5 border-b border-pane-border pb-6 last:mb-0 last:border-b-0 last:pb-0"
    >
      <div>
        <h2 id={headingId} className={SETTINGS_SECTION_HEADING_CLASS}>{COPY.heading}</h2>
        <p className="mt-1 text-sm text-text-muted">
          {COPY.lede}
          {t3SectionBelow ? <> {COPY.otherApp}</> : null}
        </p>
      </div>
      <PhoneLinkBody runtime={runtime} />
    </section>
  );
}

function PhoneLinkBody({ runtime }: { runtime: PhoneLinkRuntime }) {
  const { status, readError, switching, switchError } = usePhoneLink();
  const [highlightId, setHighlightId] = useState<string | null>(null);
  const warningId = useId();

  useEffect(() => { void loadPhoneLink(); }, []);

  useEffect(() => {
    if (!highlightId) return;
    const timer = window.setTimeout(() => setHighlightId(null), PAIRED_HIGHLIGHT_MS);
    return () => window.clearTimeout(timer);
  }, [highlightId]);

  const remove = useCallback(async (id: string) => {
    try {
      await removePhone(id);
    } catch (error) {
      throw new Error(`${COPY.devices.removeFailed} ${error instanceof Error ? error.message : String(error)}`);
    }
    return COPY.devices.removed;
  }, []);

  if (!status) {
    return readError ? (
      <StatusText
        tone="danger"
        action={(
          <button type="button" onClick={() => void loadPhoneLink()} className={settingsButtonClass("secondary", "py-0.5")}>
            {COPY.retry}
          </button>
        )}
      >
        {COPY.readFailed} {readError}
      </StatusText>
    ) : <BusyText busy>{COPY.reading}</BusyText>;
  }

  const saving = switching !== null;
  return (
    <>
      <div className="flex flex-col gap-2">
        <label className="flex items-center gap-3">
          <input
            type="checkbox"
            role="switch"
            checked={switching ?? status.enabled}
            aria-disabled={saving || undefined}
            aria-describedby={warningId}
            onChange={(event) => {
              if (!saving) void setPhoneLinkEnabled(event.currentTarget.checked);
            }}
            className={SETTINGS_SWITCH_CLASS}
          />
          <span className="text-sm text-text-primary">{COPY.switch}</span>
        </label>
        <p id={warningId} className="text-sm text-text-secondary">{COPY.warning}</p>
        <PhoneLinkState status={status} saving={saving} />
        {switchError ? <StatusText tone="danger">{COPY.switchFailed} {switchError}</StatusText> : null}
      </div>
      {status.enabled && status.listening && switching !== false ? (
        <AddPhone runtime={runtime} onPaired={setHighlightId} />
      ) : null}
      {status.enabled || status.devices.length > 0 ? (
        <PairedDeviceList
          heading={COPY.devices.heading}
          devices={status.devices.map((device) => ({
            id: device.id,
            name: device.name,
            detail: deviceDetail(device),
          }))}
          empty={COPY.devices.empty}
          removeLabel={COPY.devices.remove}
          confirmQuestion={COPY.devices.confirm}
          onRemove={remove}
          highlightId={highlightId}
        />
      ) : null}
    </>
  );
}

function PhoneLinkState({ status, saving }: { status: PhoneLinkStatus; saving: boolean }) {
  if (saving) return <BusyText busy>{COPY.saving}</BusyText>;
  if (!status.enabled) {
    return (
      <>
        <p className="text-sm text-text-muted">{COPY.off}</p>
        {status.problem ? <StatusText tone="attention">{status.problem}</StatusText> : null}
      </>
    );
  }
  if (status.problem) {
    return (
      <StatusText
        tone="danger"
        action={(
          <button type="button" onClick={() => void setPhoneLinkEnabled(true)} className={settingsButtonClass("secondary", "py-0.5")}>
            {COPY.retry}
          </button>
        )}
      >
        {COPY.notListening} {status.problem}
      </StatusText>
    );
  }
  return status.listening
    ? <StatusText tone="success" live={false}>{COPY.on}</StatusText>
    : <StatusText tone="neutral">{COPY.starting}</StatusText>;
}
