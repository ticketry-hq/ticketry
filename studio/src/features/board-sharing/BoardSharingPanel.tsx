import { useLayoutEffect, useRef, useState } from "react";
import { studioRuntime } from "../../runtime";
import type { BoardLeaveResult, BoardLinkedMac, BoardPersonChoice } from "../../runtime/boardSharing";
import { SettingsStatusLine, SettingsSubsection, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { boardLinkRequirementText } from "./boardLinkRequirementText";
import { BoardJournalStatus } from "./BoardJournalStatus";
import { BoardSharingConfirmation, type BoardSharingAction } from "./BoardSharingConfirmation";
import { protectedText } from "./boardSyncNoticeText";
import { useBoardSharingReadiness, useBoardSharingStatus } from "./boardSharingState";
import { RemoteLaunchConsentSwitch } from "./RemoteLaunchConsentSwitch";
import { removeBoardMac } from "./removeBoardMac";
import { useBoardMacs } from "./useBoardMacs";
import { useRemoteLaunchConsent } from "./useRemoteLaunchConsent";

const requirementText = boardLinkRequirementText;

function MacRequirements({ mac }: { mac: BoardLinkedMac }) {
  // A fact the other Mac reported as missing is listed above; only the rest stays unknown.
  const unknown = mac.checkedOnMac === true ? "" : [
    !mac.missing.includes("inbound-full-access") && "its full-access link back to this Mac",
    !mac.missing.includes("preview-tunnel") && "its preview tunnel",
  ].filter(Boolean).join(" and ");
  if (!mac.missing.length && !unknown) return null;
  return (
    <ul>
      {mac.missing.map((item) => <li key={item}>{requirementText(item, mac.name)}</li>)}
      {unknown && <li>Not checked on {mac.name}: {unknown}.</li>}
    </ul>
  );
}

const numberReturnText: Record<BoardLeaveResult["numberReturn"], string> = {
  returned: "Unused ticket numbers were returned to the shared board.",
  "not-connected": "No connected Mac was available to receive unused ticket numbers.",
  unconfirmed: "Ticketry couldn’t confirm whether unused ticket numbers were returned.",
};

export function BoardSharingPanel({ chooseModuleFolders }: { chooseModuleFolders(): void }) {
  const runtime = studioRuntime().boardSharing;
  const check = useBoardSharingReadiness();
  const state = useBoardSharingStatus();
  const query = useBoardMacs(Boolean(runtime));
  const [action, setAction] = useState<BoardSharingAction | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [backupPath, setBackupPath] = useState<string | null>(null);
  const [leaveResult, setLeaveResult] = useState<BoardLeaveResult | null>(null);
  const [retryingNumberReturn, setRetryingNumberReturn] = useState(false);
  const numberReturn = leaveResult?.numberReturn ?? state.leaveNumberReturn;
  const consentSetting = useRemoteLaunchConsent();
  const macs = (query.data?.boardMacs.nodes ?? [])
    .filter((mac) => !state.departedMacIds?.includes(mac.id));
  const readiness = check.readiness ?? state.readiness;
  const sharingOn = !runtime && check.readsLocally ? "Board sharing is configured on this Mac." : "Sharing is on for this Mac.";
  const localT3Ready = readiness.kind === "available" && readiness.activationReady !== false;
  const canActivate = runtime?.activate && localT3Ready && !state.needsFreshEnrollment;
  const canToggle = state.enabled ? runtime?.leave : canActivate;
  const linkedMacIds = new Set(
    readiness.kind === "available" ? readiness.macs.map((mac) => mac.boardMacId) : [],
  );
  const controlsDisabled = busy || Boolean(action) || Boolean(check.readsLocally && backupPath);
  const previousControl = useRef<HTMLButtonElement | null>(null);
  const membershipStatus = useRef<HTMLParagraphElement>(null);
  const numberReturnStatus = useRef<HTMLParagraphElement>(null);
  const joinReceipt = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (action || busy || !previousControl.current) return;
    const control = previousControl.current;
    previousControl.current = null;
    if (control.isConnected) control.focus();
    else (joinReceipt.current ?? numberReturnStatus.current ?? membershipStatus.current)?.focus();
  }, [action, busy]);

  if (check.loading) {
    return <SettingsSubsection title="Board sharing" headingRole="section" className="space-y-3">
      <p role="status">Checking T3 Code links on this Mac and linked Macs…</p>
    </SettingsSubsection>;
  }

  const open = (next: BoardSharingAction, control: HTMLButtonElement) => {
    previousControl.current = control;
    setError(null);
    setLeaveResult(null);
    setAction(next);
  };

  async function preview(mac: BoardLinkedMac, control: HTMLButtonElement) {
    if (!runtime?.previewJoin || busy) return;
    setError(null);
    setBusy(true);
    try {
      const preview = await runtime.previewJoin(mac.linkId);
      open({
        kind: "join", id: mac.linkId, name: mac.name,
        ...(preview.sourceMacId ? { sourceMacId: preview.sourceMacId } : {}),
        people: preview.people,
      }, control);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "Ticketry could not check the other Mac.");
    } finally {
      setBusy(false);
    }
  }

  async function confirm(person: BoardPersonChoice, acceptsRemoteLaunches?: boolean) {
    if (!runtime || !action || busy) return;
    setError(null);
    setBusy(true);
    const consent: [] | [boolean] = acceptsRemoteLaunches === undefined ? [] : [acceptsRemoteLaunches];
    try {
      switch (action.kind) {
        case "activate":
          if (person.kind === "new") await runtime.activate?.(person.name, ...consent);
          break;
        case "join": {
          if (!runtime.join) return;
          const result = action.sourceMacId
            ? await runtime.join(action.id, person, acceptsRemoteLaunches, action.sourceMacId)
            : await runtime.join(action.id, person, ...consent);
          setBackupPath(result.backupPath);
          break;
        }
        case "leave": {
          const result = await runtime.leave?.();
          if (result) setLeaveResult(result);
          break;
        }
        case "remove":
          await removeBoardMac(action.id);
          break;
      }
      setAction(null);
      if (action.kind === "join" && action.sourceMacId) return;
      void query.refetch().catch(() => {});
      if (consent.length) void consentSetting.refresh().catch(() => {});
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "Ticketry could not complete the board sharing change.");
    } finally {
      setBusy(false);
    }
  }

  async function retryNumberReturn(control: HTMLButtonElement) {
    if (!runtime?.leave || busy) return;
    previousControl.current = control;
    setError(null);
    setBusy(true);
    setRetryingNumberReturn(true);
    try {
      const result = await runtime.leave(true);
      if (result) setLeaveResult(result);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "Ticketry couldn’t retry the number return.");
    } finally {
      setRetryingNumberReturn(false);
      setBusy(false);
    }
  }

  const removeControl = (mac: { id: string; name: string }) => (
    <button
      type="button"
      className={settingsButtonClass("secondary")}
      disabled={controlsDisabled}
      onClick={(event) => open({ kind: "remove", id: mac.id, name: mac.name }, event.currentTarget)}
    >
      Remove {mac.name}
    </button>
  );

  return (
    <SettingsSubsection title="Board sharing" headingRole="section" className="space-y-3">
      {!check.failed && <p ref={membershipStatus} role="status" tabIndex={-1}>{state.enabled ? sharingOn : "Sharing is off for this Mac."}</p>}
      {!check.failed && <BoardJournalStatus state={state} macs={query.data?.boardMacs.nodes ?? []} />}
      {numberReturn && (
        <p ref={numberReturnStatus} role="status" tabIndex={-1}>
          This Mac kept its copy of the board. {retryingNumberReturn ? "Retrying the number return…" : numberReturnText[numberReturn]}
        </p>
      )}
      {numberReturn === "unconfirmed" && runtime?.leave && (
        <button type="button" className={settingsButtonClass("secondary")} disabled={controlsDisabled}
          onClick={(event) => void retryNumberReturn(event.currentTarget)}>
          Retry number return
        </button>
      )}
      {readiness.kind === "unavailable" && check.readsLocally
        && <SettingsStatusLine tone="danger">Couldn’t verify local T3 Code links.{" "}
          <button type="button" className={settingsButtonClass("secondary")} onClick={check.retry}>Retry</button>
        </SettingsStatusLine>}
      {(readiness.kind === "unsupported" || (readiness.kind === "unavailable" && !check.readsLocally))
        && <p>Ticketry can’t verify T3 Code links in this build. Board sharing is unavailable.</p>}
      {readiness.kind === "not-my-t3-code"
        && <p>Set this Mac’s My T3 Code connection as the default under Conversations → Chat devices.</p>}
      {canToggle && (
        <button
          type="button"
          role="switch"
          aria-label="Share this board"
          aria-checked={state.enabled}
          disabled={controlsDisabled}
          onClick={(event) => open({ kind: state.enabled ? "leave" : "activate" }, event.currentTarget)}
          className={settingsButtonClass("secondary")}
        >
          {state.enabled ? "Turn sharing off" : "Turn sharing on"}
        </button>
      )}
      {busy && !action && <p role="status">Checking the other Mac…</p>}
      {!action && (
        <div className="space-y-1">
          <RemoteLaunchConsentSwitch
            checked={consentSetting.checked}
            disabled={controlsDisabled || !consentSetting.ready}
            busy={consentSetting.saving}
            onChange={(enabled) => void consentSetting.save(enabled)}
          />
          {consentSetting.loadError && <SettingsStatusLine tone="danger">
            Couldn’t load this Mac’s launch setting.{" "}
            <button type="button" className={settingsButtonClass("secondary")}
              onClick={() => { void consentSetting.refresh().catch(() => {}); }}>Retry</button>
          </SettingsStatusLine>}
          {consentSetting.saveError && <SettingsStatusLine tone="danger">Couldn’t save this Mac’s launch setting. Try the switch again.</SettingsStatusLine>}
        </div>
      )}
      {readiness.kind === "available" && (
        <>
          {!runtime && check.readsLocally && <p>Only local T3 Code links are checked here. Board sharing controls are unavailable.</p>}
          {runtime?.activate && !state.enabled && readiness.activationReady === false && !readiness.localMissing?.length
            && <p>Ticketry needs to verify the local T3 Code settings and pairing permissions before sharing.</p>}
          {state.needsFreshEnrollment && state.journal?.join?.state !== "expired"
            && <p>Check a linked Mac to join its board again.</p>}
          {readiness.localMissing && readiness.localMissing.length > 0
            && <ul>{readiness.localMissing.map((item) => <li key={item}>{requirementText(item)}</li>)}</ul>}
          {readiness.macs.length === 0 && <p>Link another Mac through Linked environments in T3 Code.</p>}
          {readiness.macs.map((mac) => {
            const member = macs.find((row) => row.id === mac.boardMacId);
            return (
              <section key={mac.linkId} aria-label={mac.name} className="space-y-2 border-t border-pane-border py-3">
                <h3 className="font-medium">{mac.name}</h3>
                {member && state.enabled && (
                  <>
                    <p>On this board{member.person ? ` · ${member.person.name}` : ""}</p>
                    {state.peers[member.id]?.kind === "protected" && <p>{protectedText(member.name)}</p>}
                    {runtime && state.localMacId && member.id !== state.localMacId && removeControl(member)}
                  </>
                )}
                <MacRequirements mac={mac} />
                {mac.board === "unreachable" && <p>Check that Ticketry is running on {mac.name}.</p>}
                {mac.board === "sharing-off" && <p>Turn on Board sharing in Ticketry on {mac.name}.</p>}
                {runtime?.previewJoin && runtime.join && !backupPath && mac.missing.length === 0
                  && (mac.board === "reachable" || (mac.board === "unchecked" && localT3Ready && !state.enabled))
                  && !(member && state.enabled) && (
                  <button
                    type="button"
                    className={settingsButtonClass("secondary")}
                    disabled={controlsDisabled}
                    onClick={(event) => void preview(mac, event.currentTarget)}
                  >
                    {mac.board === "unchecked" ? "Check board on " : "Join board on "}{mac.name}
                  </button>
                )}
              </section>
            );
          })}
        </>
      )}
      {state.enabled && state.localMacId && macs
        .filter((mac) => mac.id !== state.localMacId && !linkedMacIds.has(mac.id))
        .map((mac) => (
          <section key={mac.id} className="space-y-2 border-t border-pane-border py-3">
            <h3 className="font-medium">{mac.name}</h3>
            <p>On this board{mac.person ? ` · ${mac.person.name}` : ""}</p>
            {state.peers[mac.id]?.kind === "protected" && <p>{protectedText(mac.name)}</p>}
            {runtime && removeControl(mac)}
          </section>
        ))}
      {action && <BoardSharingConfirmation action={action} busy={busy} cancel={() => setAction(null)} acceptsRemoteLaunches={consentSetting.ready ? consentSetting.checked : undefined} confirm={(person, consent) => void confirm(person, consent)} />}
      {error && <SettingsStatusLine tone="danger">{error}</SettingsStatusLine>}
      {backupPath && (
        <div ref={joinReceipt} role="status" tabIndex={-1}>
          <p>Board joined. The backup is saved at <code className="break-all">{backupPath}</code>.</p>
          <p>Choose Module folders in Module Manager for the modules on this board.</p>
          {check.readsLocally
            ? <button type="button" className={settingsButtonClass("secondary")} onClick={() => window.location.reload()}>Reload Studio</button>
            : <button type="button" className={settingsButtonClass("secondary")} onClick={chooseModuleFolders}>Open Module Manager</button>}
        </div>
      )}
    </SettingsSubsection>
  );
}
