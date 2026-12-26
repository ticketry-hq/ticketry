import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import type { PhoneAccessRuntime, PhoneDevice } from "../../runtime";
import { SETTINGS_SECTION_HEADING_CLASS } from "../../shared/ui/SettingsPrimitives";
import {
  chatTabStateView,
  hostedChatTabState,
  useChatHostCheckTimedOut,
  useChatHostInstall,
  useChatHostStatus,
} from "../agent-chat";
import { PairedPhoneList } from "./PairedPhoneList";
import { pairBlockedReason } from "./pairAvailability";
import {
  applyDevices,
  listenForConnectStatus,
  loadPhoneAccess,
  phoneAccessStore,
  phoneRuntime,
  usePhoneAccess,
} from "./phoneAccessStore";
import { PhoneHostBlock } from "./PhoneHostBlock";
import { PhonePairingCode } from "./PhonePairingCode";
import { PHONE_COPY } from "./phonePairingCopy";
import { PhoneRouteSection } from "./PhoneRouteSection";
import { PhoneChecking, PhoneUnavailable } from "./PhoneUnavailable";

/** One more read after this long when the first said `notStarted` (D-73). */
export const NOT_STARTED_REREAD_MS = 5000;
export const PAIRED_HIGHLIGHT_MS = 3000;
const NOT_STARTED = "noChatHost.notStarted";
const ATTACHED = "noChatHost.attached";

function PhoneFrame({ heading, lede, children }: { heading: string; lede: string; children: ReactNode }) {
  return (
    <section aria-labelledby="phone-settings-heading" className="flex max-w-3xl flex-col gap-5">
      <div>
        <h2 id="phone-settings-heading" className={SETTINGS_SECTION_HEADING_CLASS}>{heading}</h2>
        <p className="mt-1 text-sm text-text-muted">{lede}</p>
      </div>
      {children}
    </section>
  );
}

/**
 * Settings > Phone. See docs/feature-map/phone-pairing.md. Below Ticketry's own
 * phone app the heading names T3 Code, so nobody scans or types the wrong code.
 */
export function PhonePairingPanel({ besideTicketryPhone = false }: { besideTicketryPhone?: boolean }) {
  const runtime = phoneRuntime();
  const attached = useChatHostInstall()?.state === "attached";
  return (
    <PhoneFrame
      heading={besideTicketryPhone ? PHONE_COPY.headingBesideTicketry : PHONE_COPY.heading}
      lede={attached ? PHONE_COPY.ledeAttached : PHONE_COPY.lede}
    >
      {runtime ? <PhonePairingBody runtime={runtime} /> : (
        <p className="text-sm text-text-secondary">{PHONE_COPY.desktopOnly}</p>
      )}
    </PhoneFrame>
  );
}

function PhonePairingBody({ runtime }: { runtime: PhoneAccessRuntime }) {
  const { overview, loading, loadError, saving, saveError, routeRevision, connectRevision } = usePhoneAccess();
  const liveHost = useChatHostStatus();
  const checkTimedOut = useChatHostCheckTimedOut();
  const install = useChatHostInstall();
  const [draftEdited, setDraftEdited] = useState(false);
  const [highlightId, setHighlightId] = useState<string | null>(null);
  const [notStartedReads, setNotStartedReads] = useState(0);
  const hostBlock = useRef<HTMLDivElement | null>(null);
  const wasReady = useRef<boolean | null>(null);

  const mounted = useRef(true);
  const readCountingNotStarted = useCallback(async () => {
    await loadPhoneAccess();
    if (mounted.current && phoneAccessStore.getState().loadError === NOT_STARTED) {
      setNotStartedReads((reads) => reads + 1);
    }
  }, []);

  // Listen for T3 Connect refreshes first, so an event sent during the read is kept.
  useEffect(() => {
    mounted.current = true;
    let stop = () => {};
    void listenForConnectStatus().then((unlisten) => {
      if (!mounted.current) return unlisten();
      stop = unlisten;
      void readCountingNotStarted();
    });
    return () => {
      mounted.current = false;
      stop();
    };
  }, [readCountingNotStarted]);

  // A re-read after "no chat host" keeps that line (and the keyboard on it)
  // until the answer arrives, rather than flashing Checking.
  const lastNoHost = useRef<string | null>(null);
  if (loadError) lastNoHost.current = loadError.startsWith("noChatHost.") ? loadError : null;
  else if (overview) lastNoHost.current = null;
  const shownError = loadError ?? (loading ? lastNoHost.current : null);
  const notStarted = shownError === NOT_STARTED;
  useEffect(() => {
    if (notStartedReads !== 1) return;
    const timer = window.setTimeout(() => void readCountingNotStarted(), NOT_STARTED_REREAD_MS);
    return () => window.clearTimeout(timer);
  }, [notStartedReads]);

  const host = overview && liveHost.state === "unknown" ? overview.host : liveHost;
  const hostReady = host.state === "ready";

  // With no overview yet (the first read said no chat host), read again once
  // the install completes or the host becomes Ready (Phase 5).
  const installed = install?.state === "installed" || install?.state === "external";
  const seen = useRef({ install: install?.state ?? null, host: host.state });
  useEffect(() => {
    // A change seen while a read is out waits for it, then reads once more.
    if (loading && !overview) return;
    const before = seen.current;
    seen.current = { install: install?.state ?? null, host: host.state };
    const becameInstalled = installed && before.install !== null
      && before.install !== "installed" && before.install !== "external";
    // From a known state only: the first status read is not a change.
    const becameReady = hostReady && before.host !== "unknown" && before.host !== "ready";
    if (overview || !(becameInstalled || becameReady)) return;
    setNotStartedReads(0);
    void readCountingNotStarted();
  }, [install?.state, installed, host.state, hostReady, overview, loading, readCountingNotStarted]);

  // On Ready, read again; on leaving Ready, the code unmounts (and is withdrawn).
  useEffect(() => {
    if (!overview) return;
    const before = wasReady.current;
    wasReady.current = hostReady;
    if (before === false && hostReady) void loadPhoneAccess();
    if (before === true && !hostReady) {
      const active = document.activeElement;
      if (!active || active === document.body) {
        const target = hostBlock.current?.querySelector<HTMLElement>("[data-host-action]") ?? hostBlock.current;
        target?.focus();
      }
    }
  }, [hostReady, overview]);

  useEffect(() => {
    if (!highlightId) return;
    const timer = window.setTimeout(() => setHighlightId(null), PAIRED_HIGHLIGHT_MS);
    return () => window.clearTimeout(timer);
  }, [highlightId]);

  const onPaired = useCallback((devices: readonly PhoneDevice[]) => {
    const before = new Set((overview?.devices ?? []).map((device) => device.sessionId));
    applyDevices(devices);
    setHighlightId(devices.find((device) => !before.has(device.sessionId))?.sessionId ?? null);
  }, [overview?.devices]);

  // An attached launch pairs phones in T3 Code itself (Phase 6 D18): no route,
  // pairing or device list, whatever the read answers (it answers `attached`).
  if (install?.state === "attached") return <PhoneUnavailable code={ATTACHED} />;

  // notStarted reads as Checking until the second read says it again.
  const stillChecking = !shownError || (notStarted && notStartedReads < 2);
  if (!overview) return stillChecking || !shownError ? <PhoneChecking /> : <PhoneUnavailable code={shownError} />;

  const hosted = hostedChatTabState(host, "live", { checkTimedOut, install });
  return (
    <>
      {loadError && !notStarted ? <PhoneUnavailable code={loadError} /> : null}
      {hostReady ? null : (
        <PhoneHostBlock
          ref={hostBlock}
          view={chatTabStateView(hosted.state, hosted.reason, { install })}
          checking={hosted.state === "host-checking"}
        />
      )}
      <PhoneRouteSection
        overview={overview}
        host={host}
        loading={loading}
        saving={saving}
        saveError={saveError}
        connectRevision={connectRevision}
        onDraftEdited={setDraftEdited}
      />
      {hostReady ? (
        <>
          <PhonePairingCode
            runtime={runtime}
            routeRevision={routeRevision}
            blockedReason={pairBlockedReason(overview, { draftEdited, checking: saving || loading })}
            phoneApp={overview.phoneApp}
            onPaired={onPaired}
            onExpired={applyDevices}
            onUnconfirmed={() => void loadPhoneAccess()}
            onAddressNotUsable={() => void loadPhoneAccess()}
          />
          <PairedPhoneList
            runtime={runtime}
            devices={overview.devices}
            devicesError={overview.devicesError}
            connectGuide={overview.connectGuide}
            highlightId={highlightId}
          />
        </>
      ) : (
        <p className="text-sm text-text-muted">{PHONE_COPY.needsHost}</p>
      )}
    </>
  );
}
