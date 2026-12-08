import { useEffect, useRef, useState } from "react";
import type { ChatHostStatus, PhoneOverview } from "../../runtime";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { retryChatHost } from "../agent-chat";
import { ConfirmStrip } from "../../shared/ui/ConfirmStrip";
import { CopyCommand } from "./CopyCommand";
import { PhoneBusyText, PhoneStatusText } from "./PhoneStatusMarks";
import { PHONE_COPY } from "./phonePairingCopy";
import { t3ConnectSteps } from "./phoneRouteGuide";

const COPY = PHONE_COPY.connect;

/**
 * idle → confirm → restarting → done. "No effect" is decided only by a
 * `phone-connect-status` event that arrives after the restart: a read may
 * answer from the desktop's cache, which can predate the restart.
 */
type RestartPhase =
  | { readonly kind: "idle" | "confirm" | "restarting" }
  | { readonly kind: "done"; readonly connectRevision: number };

interface T3ConnectRouteProps {
  readonly overview: PhoneOverview;
  readonly host: ChatHostStatus;
  readonly connectRevision: number;
  readonly onCheckAgain: () => void;
}

function ConnectStatusLine({ overview, host, onCheckAgain }: Omit<T3ConnectRouteProps, "connectRevision">) {
  const { connect, connectError, connectChecking } = overview;
  // The desktop checks T3 Connect only for a Ready host; otherwise the read
  // carries no status, which is not a failure.
  if (host.state !== "ready") return <PhoneStatusText tone="neutral">{COPY.notChecked}</PhoneStatusText>;
  // Ready, but the overview on screen was read before it: the read on Ready is coming.
  if (overview.host.state !== "ready" || (connectChecking && !connect)) {
    return <PhoneBusyText busy>{COPY.checking}</PhoneBusyText>;
  }
  const status = connectError || !connect ? (
    <PhoneStatusText
      tone="attention"
      action={connectChecking ? null : (
        <button type="button" onClick={onCheckAgain} className={settingsButtonClass("secondary", "py-0.5")}>
          {PHONE_COPY.checkAgain}
        </button>
      )}
    >
      {COPY.unreadable}
    </PhoneStatusText>
  ) : connect.linked && !connect.revoked ? (
    <PhoneStatusText tone="success">{COPY.linked}</PhoneStatusText>
  ) : (
    <PhoneStatusText tone="neutral">{COPY.notLinked}</PhoneStatusText>
  );
  return (
    <div aria-busy={connectChecking} className="flex flex-col gap-1">
      {status}
      {connectChecking ? <PhoneBusyText busy>{COPY.checking}</PhoneBusyText> : null}
    </div>
  );
}

/** T3 Connect: the link status, the four steps and Restart chat host. */
export function T3ConnectRoute({ overview, host, connectRevision, onCheckAgain }: T3ConnectRouteProps) {
  const [restart, setRestart] = useState<RestartPhase>({ kind: "idle" });
  const restartButton = useRef<HTMLButtonElement | null>(null);
  const doneLine = useRef<HTMLDivElement | null>(null);
  const steps = t3ConnectSteps(overview.connectGuide, COPY);

  useEffect(() => {
    if (restart.kind !== "restarting") return;
    if (host.state === "ready") setRestart({ kind: "done", connectRevision });
    else if (host.state !== "starting" && host.state !== "unknown") setRestart({ kind: "idle" });
  }, [connectRevision, host.state, restart.kind]);

  useEffect(() => {
    if (restart.kind === "done") doneLine.current?.focus();
  }, [restart.kind]);

  const focusRestartButton = useRef(false);
  useEffect(() => {
    if (restart.kind !== "idle" || !focusRestartButton.current) return;
    focusRestartButton.current = false;
    restartButton.current?.focus();
  }, [restart.kind]);

  function keep(): void {
    focusRestartButton.current = true;
    setRestart({ kind: "idle" });
  }

  function confirmRestart(): void {
    setRestart({ kind: "restarting" });
    void retryChatHost();
  }

  const stillNotLinked = restart.kind === "done"
    && connectRevision > restart.connectRevision
    && !overview.connectChecking
    && overview.connect !== null
    && !overview.connect.linked;

  const restartControl = restart.kind === "confirm" || restart.kind === "restarting" ? (
    <ConfirmStrip
      question={COPY.restartConfirm}
      confirmLabel={COPY.restartConfirmed}
      busy={restart.kind === "restarting"}
      onConfirm={confirmRestart}
      onKeep={keep}
    />
  ) : (
    <button
      ref={restartButton}
      type="button"
      onClick={() => setRestart({ kind: "confirm" })}
      className={settingsButtonClass("secondary", "mt-1")}
    >
      {COPY.restart}
    </button>
  );

  return (
    <div className="flex flex-col gap-3">
      <ConnectStatusLine overview={overview} host={host} onCheckAgain={onCheckAgain} />
      {restart.kind === "done" ? (
        <div ref={doneLine} tabIndex={-1} className="flex flex-col gap-1 outline-none">
          <PhoneStatusText tone="success">{COPY.restarted}</PhoneStatusText>
          {stillNotLinked ? <PhoneStatusText tone="attention">{COPY.noEffect}</PhoneStatusText> : null}
        </div>
      ) : null}
      <p className="text-sm text-text-muted">{PHONE_COPY.route.networkNote}</p>
      <ol className="flex list-decimal flex-col gap-2 pl-5 text-sm text-text-primary">
        {steps.map((step) => (
          <li key={step.text}>
            {step.text}
            {step.command ? <CopyCommand command={step.command} label={step.text} /> : null}
            {step.restartButton ? <div>{restartControl}</div> : null}
          </li>
        ))}
      </ol>
      <p className="text-sm text-text-muted">{COPY.push}</p>
    </div>
  );
}
