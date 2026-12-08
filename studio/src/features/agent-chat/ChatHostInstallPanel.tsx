import { useEffect, useId, useRef, useState } from "react";
import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import {
  SETTINGS_EYEBROW_CLASS,
  settingsButtonClass,
} from "../../shared/ui/SettingsPrimitives";
import { chatHostInstallRuntime, useChatHostInstall } from "./chatHostInstall";
import {
  CHECKING_DELAY_MS,
  CHECKING_SENTENCE,
  installCopyFor,
  type InstallCopy,
  type InstallProgressView,
} from "./chatHostInstallCopy";
import { ChatHostDownloadProgress } from "./ChatHostDownloadProgress";
import { ChatHostLine } from "./ChatHostLine";
import { ChatStateIcon } from "./ChatStateIcon";
import { LiveStatusText } from "./LiveStatusText";
import { useInstallCommand } from "./useInstallCommand";
import { useInstallFocus } from "./useInstallFocus";

/** True once `active` has lasted `afterMs`; resets when it ends. */
function useDelayedFlag(active: boolean, afterMs: number): boolean {
  const [shown, setShown] = useState(false);
  useEffect(() => {
    setShown(false);
    if (!active) return;
    const timer = window.setTimeout(() => setShown(true), afterMs);
    return () => window.clearTimeout(timer);
  }, [active, afterMs]);
  return shown;
}

/** The bar's last determinate value, kept while a retry waits (the bar keeps its value). */
function useHeldProgress(status: ChatHostInstallStatus | null, copy: InstallCopy | null) {
  const held = useRef<InstallProgressView | null>(null);
  if (status?.state === "downloading" && copy?.progress) held.current = copy.progress;
  else if (status?.state !== "retrying") held.current = null;
  if (status?.state === "retrying" && held.current) {
    return { percent: held.current.percent, valueText: copy?.progress?.valueText ?? "" };
  }
  return copy?.progress ?? null;
}

/**
 * Settings > Conversations "Chat host": the pinned T3 Code's install state,
 * its progress and the one or two buttons each state offers (D-43 to D-45).
 * Nothing downloads without a click, and every download button states its
 * size. Desktop only: the browser runtime has no install member (D-52).
 */
export function ChatHostInstallPanel() {
  const status = useChatHostInstall();
  // An attached launch installs nothing: Settings shows the chat server instead.
  if (!chatHostInstallRuntime() || status?.state === "unsupported" || status?.state === "attached") return null;
  return <InstallPanelBody status={status} />;
}

function InstallPanelBody({ status }: { status: ChatHostInstallStatus | null }) {
  const headingId = useId();
  const statusRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLButtonElement | null>(null);
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const { run, refusal } = useInstallCommand();
  const checking = status === null || status.state === "checking";
  const checkingShown = useDelayedFlag(checking, CHECKING_DELAY_MS);
  const copy = status && !checking ? installCopyFor(status) : null;
  const progress = useHeldProgress(status, copy);
  const actions = copy?.actions ?? [];
  const focus = useInstallFocus({
    stateKey: status?.state ?? null,
    fallback: () => statusRef.current,
    main: () => (actions.length > 0 ? mainRef.current : null),
  });
  const sentence = checking ? (checkingShown ? CHECKING_SENTENCE : "") : copy?.sentence ?? "";
  const tone = copy?.tone ?? "neutral";
  const hostShown = status?.state === "installed" || status?.state === "external";

  return (
    <section
      aria-labelledby={headingId}
      data-testid="chat-host-install-panel"
      data-state={status?.state ?? "unread"}
      className="border-t border-pane-border pt-4"
      onFocus={focus.onFocus}
      onBlur={focus.onBlur}
      onKeyDown={focus.onKeyDown}
    >
      <h3 id={headingId} className={SETTINGS_EYEBROW_CLASS}>Chat host</h3>
      <div
        ref={statusRef}
        tabIndex={-1}
        data-testid="chat-host-install-status"
        className={`mt-2 flex items-start gap-2 text-sm outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent ${
          tone === "error" ? "text-lifecycle-danger" : tone === "warning" ? "text-lifecycle-attention" : "text-text-primary"
        }`}
      >
        {tone === "neutral" ? null : <ChatStateIcon kind={tone} />}
        <p className={sentence ? "" : "sr-only"}>
          <LiveStatusText text={sentence} live={copy?.live ?? null} alert={tone === "error"} />
        </p>
      </div>
      {progress ? (
        <ChatHostDownloadProgress progress={progress} label="Chat host install progress" className="mt-2" />
      ) : null}
      {actions.length > 0 ? (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          {actions.map((action, index) => (
            <button
              key={index === 0 ? "main" : "secondary"}
              ref={(element) => {
                buttons.current[index] = element;
                if (index === 0) mainRef.current = element;
              }}
              type="button"
              data-command={action.command}
              onClick={() => void run(action.command, buttons.current[index])}
              className={settingsButtonClass(
                index === 0 && action.command !== "cancel" ? "primary" : "secondary",
              )}
            >
              {action.label}
            </button>
          ))}
        </div>
      ) : null}
      {refusal ? (
        <p role="alert" data-testid="chat-host-install-refusal" className="mt-2 text-sm text-lifecycle-danger">
          <span aria-hidden="true">! </span>
          {refusal.text}
        </p>
      ) : null}
      {hostShown ? <ChatHostLine install={status} /> : null}
    </section>
  );
}
