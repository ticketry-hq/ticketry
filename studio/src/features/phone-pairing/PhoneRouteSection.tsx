import { useState } from "react";
import type { ChatHostStatus, PhoneOverview, PhoneRoute } from "../../runtime";
import { SegmentedControl, type SegmentedOption } from "../../shared/ui/SegmentedControl";
import { SETTINGS_EYEBROW_CLASS, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { PhoneAddressRoute } from "./PhoneAddressRoute";
import { loadPhoneAccess, savePhoneRoute } from "./phoneAccessStore";
import { PhoneStatusText } from "./PhoneStatusMarks";
import { PHONE_COPY, phoneFailureCopy } from "./phonePairingCopy";
import { T3ConnectRoute } from "./T3ConnectRoute";

type RouteMode = "address" | "t3Connect";

const MODES: readonly SegmentedOption<RouteMode>[] = [
  { value: "address", label: PHONE_COPY.route.addressMode },
  { value: "t3Connect", label: PHONE_COPY.route.connectMode },
];

interface PhoneRouteSectionProps {
  readonly overview: PhoneOverview;
  readonly host: ChatHostStatus;
  readonly loading: boolean;
  readonly saving: boolean;
  readonly saveError: string | null;
  readonly connectRevision: number;
  readonly onDraftEdited: (edited: boolean) => void;
}

/**
 * Route: how the phone reaches this Mac. Switching mode saves at once; the
 * desktop keeps the address as `lastOrigin`, which switching back restores.
 * Ticketry runs neither tailscale nor t3 connect.
 */
export function PhoneRouteSection({
  overview,
  host,
  loading,
  saving,
  saveError,
  connectRevision,
  onDraftEdited,
}: PhoneRouteSectionProps) {
  const [lastAttempt, setLastAttempt] = useState<PhoneRoute | null>(null);
  const mode: RouteMode = overview.route.kind === "t3Connect" ? "t3Connect" : "address";
  const hostReady = host.state === "ready";

  function save(route: PhoneRoute): Promise<boolean> {
    setLastAttempt(route);
    return savePhoneRoute(route);
  }

  function switchMode(next: RouteMode): void {
    if (next === "t3Connect") {
      onDraftEdited(false);
      void save({ kind: "t3Connect" });
      return;
    }
    const lastOrigin = overview.route.kind === "t3Connect" ? overview.route.lastOrigin : undefined;
    void save(lastOrigin ? { kind: "address", origin: lastOrigin } : { kind: "notSet" });
  }

  const invalidWhy = saveError?.startsWith("invalidAddress.")
    ? saveError.slice("invalidAddress.".length)
    : null;
  const saveFailed = saveError && !invalidWhy ? saveError : null;

  return (
    <section aria-labelledby="phone-route-heading" className="flex flex-col gap-3">
      <h3 id="phone-route-heading" className={SETTINGS_EYEBROW_CLASS}>{PHONE_COPY.route.heading}</h3>
      <SegmentedControl
        label={PHONE_COPY.route.modeLabel}
        options={MODES}
        value={mode}
        onChange={switchMode}
        busy={saving}
      />
      {saveFailed ? (
        <PhoneStatusText
          tone="danger"
          action={lastAttempt ? (
            <button
              type="button"
              onClick={() => void save(lastAttempt)}
              className={settingsButtonClass("secondary", "py-0.5")}
            >
              {PHONE_COPY.retry}
            </button>
          ) : null}
        >
          {saveFailed === "routeNotSaved"
            ? PHONE_COPY.route.saveFailed
            : `${PHONE_COPY.route.saveFailed} ${phoneFailureCopy(saveFailed)}`}
        </PhoneStatusText>
      ) : null}
      {mode === "address" ? (
        <PhoneAddressRoute
          overview={overview}
          hostReady={hostReady}
          checking={saving || loading}
          saving={saving}
          invalidWhy={invalidWhy}
          onSave={(origin) => save({ kind: "address", origin })}
          onCheckAgain={() => void loadPhoneAccess()}
          onDraftEdited={onDraftEdited}
        />
      ) : (
        <T3ConnectRoute
          overview={overview}
          host={host}
          connectRevision={connectRevision}
          onCheckAgain={() => void loadPhoneAccess()}
        />
      )}
    </section>
  );
}
