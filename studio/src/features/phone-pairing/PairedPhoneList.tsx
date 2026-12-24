import { PhoneAccessFailure, type ConnectGuide, type PhoneAccessRuntime, type PhoneDevice } from "../../runtime";
import { CopyCommand } from "../../shared/ui/CopyCommand";
import { PairedDeviceList } from "../../shared/ui/PairedDeviceList";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { StatusText } from "../../shared/ui/StatusText";
import { applyDevices, loadPhoneAccess, removeDevice } from "./phoneAccessStore";
import { PHONE_COPY, phoneFailureCopy } from "./phonePairingCopy";
import { pairedPhoneDates, pairedPhoneName } from "./pairedPhoneText";
import { connectDeviceCommand } from "./phoneRouteGuide";

const COPY = PHONE_COPY.devices;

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
  async function revoke(sessionId: string): Promise<string> {
    try {
      const result = await runtime.revokeDevice(sessionId);
      if (result.devices) applyDevices(result.devices);
      else removeDevice(sessionId);
      return result.outcome === "revoked" ? COPY.revoked : COPY.alreadyRemoved;
    } catch (error) {
      const code = error instanceof PhoneAccessFailure ? error.code : "unreadable";
      throw new Error(`${COPY.revokeFailed} ${phoneFailureCopy(code)}`);
    }
  }

  return (
    <PairedDeviceList
      heading={COPY.heading}
      devices={(devices ?? []).map((device) => ({
        id: device.sessionId,
        name: pairedPhoneName(device),
        detail: pairedPhoneDates(device),
      }))}
      empty={COPY.empty}
      problem={devicesError ? (
        <StatusText
          tone="danger"
          action={(
            <button type="button" onClick={() => void loadPhoneAccess()} className={settingsButtonClass("secondary", "py-0.5")}>
              {PHONE_COPY.retry}
            </button>
          )}
        >
          {COPY.listFailed}
        </StatusText>
      ) : undefined}
      removeLabel={COPY.revoke}
      confirmQuestion={COPY.revokeConfirm}
      onRemove={revoke}
      highlightId={highlightId}
      footnote={(
        <div className="text-sm text-text-muted">
          {COPY.footnote}
          <CopyCommand command={connectDeviceCommand(connectGuide)} label={COPY.footnote} />
        </div>
      )}
    />
  );
}
