import { useId, useLayoutEffect, useRef, useState } from "react";
import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { chatHostReinstallCopy } from "./chatHostInstallCopy";
import { useInstallCommand } from "./useInstallCommand";

/**
 * Reinstall for a managed chat host macOS would not run (spawnFailed), whose
 * sentence sends the person here. It deletes the installed copy, so it asks
 * first: the question names the version and the download size, the keyboard
 * starts on Keep it, and Esc or Keep it puts focus back on Reinstall….
 */
export function ChatHostReinstallConfirm({ install }: { install: ChatHostInstallStatus }) {
  const [asking, setAsking] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const keep = useRef<HTMLButtonElement>(null);
  const confirmButton = useRef<HTMLButtonElement>(null);
  const wasAsking = useRef(false);
  const textId = useId();
  const { run, refusal } = useInstallCommand();
  const copy = chatHostReinstallCopy(install);

  useLayoutEffect(() => {
    if (asking) keep.current?.focus();
    else if (wasAsking.current) opener.current?.focus();
    wasAsking.current = asking;
  }, [asking]);

  const refusalLine = refusal ? (
    <span role="alert" className="basis-full text-xs text-lifecycle-danger">
      <span aria-hidden="true">! </span>
      {refusal.text}
    </span>
  ) : null;

  if (!asking) {
    return (
      <>
        <button ref={opener} type="button" onClick={() => setAsking(true)} className={settingsButtonClass("secondary", "py-0.5")}>
          Reinstall…
        </button>
        {refusalLine}
      </>
    );
  }
  return (
    <div
      role="group"
      aria-label="Reinstall the chat host"
      aria-describedby={textId}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.stopPropagation();
        setAsking(false);
      }}
      className="flex basis-full flex-wrap items-center gap-2 border border-pane-border px-3 py-2"
    >
      <p id={textId} className="basis-full text-sm text-text-primary">{copy.confirm}</p>
      <button
        ref={confirmButton}
        type="button"
        onClick={() => void run("reinstall", confirmButton.current)}
        className={settingsButtonClass("primary")}
      >
        {copy.label}
      </button>
      <button ref={keep} type="button" onClick={() => setAsking(false)} className={settingsButtonClass("secondary")}>
        Keep it
      </button>
      {refusalLine}
    </div>
  );
}
