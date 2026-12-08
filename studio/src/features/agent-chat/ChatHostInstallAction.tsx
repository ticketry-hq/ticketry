import { useRef } from "react";
import { useModalStore } from "../../shared/modal/modalStore";
import type { ChatHostInstallCommand } from "./chatHostInstall";
import { useInstallCommand } from "./useInstallCommand";

/** The small button of a chat note (composer, tab body, Phone panel). */
export const CHAT_NOTE_BUTTON_CLASS =
  "border border-pane-border px-2 py-0.5 text-xs text-text-primary hover:bg-pane-title focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent";

/**
 * The small form of the install panel's main action, for the composer note,
 * a hosted chat's body and the Phone panel: one button, an optional Open
 * Settings, and the inline refusal line under them.
 */
export function ChatHostInstallAction({
  command,
  label,
  openSettings = false,
  className = "",
}: {
  command: ChatHostInstallCommand;
  label: string;
  /** Also offer Open Settings at Conversations, where the full panel says more (failed). */
  openSettings?: boolean;
  className?: string;
}) {
  const { run, refusal } = useInstallCommand();
  const button = useRef<HTMLButtonElement>(null);
  return (
    <span className={`inline-flex flex-col items-start gap-1 ${className}`}>
      <span className="inline-flex flex-wrap items-center gap-2">
        <button
          ref={button}
          type="button"
          data-testid="chat-host-install-action"
          onClick={() => void run(command, button.current)}
          className={CHAT_NOTE_BUTTON_CLASS}
        >
          {label}
        </button>
        {openSettings ? (
          <button
            type="button"
            onClick={() => useModalStore.getState().openSettingsAt("instant")}
            className={CHAT_NOTE_BUTTON_CLASS}
          >
            Open Settings
          </button>
        ) : null}
      </span>
      {refusal ? (
        <span role="alert" className="text-xs text-lifecycle-danger">
          <span aria-hidden="true">! </span>
          {refusal.text}
        </span>
      ) : null}
    </span>
  );
}
