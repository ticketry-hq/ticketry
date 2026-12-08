import { forwardRef, useEffect, useState } from "react";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import {
  ChatHostDownloadProgress,
  ChatHostInstallAction,
  checkChatHostAgain,
  retryChatHost,
  type ChatTabStateView,
} from "../agent-chat";
import { PhoneBusyText, PhoneStatusText } from "./PhoneStatusMarks";

/**
 * The chat host's state, drawn from the chat tab's own view (D-67): the same
 * message, delayed text, icon and action, so the two never disagree.
 */
export const PhoneHostBlock = forwardRef<HTMLDivElement, { view: ChatTabStateView; checking?: boolean }>(
  function PhoneHostBlock({ view, checking = false }, ref) {
    const [delayedShown, setDelayedShown] = useState(false);
    const delay = view.delayed?.afterMs ?? null;
    useEffect(() => {
      setDelayedShown(false);
      if (delay === null) return;
      const timer = window.setTimeout(() => setDelayedShown(true), delay);
      return () => window.clearTimeout(timer);
    }, [delay]);

    const action = view.action;
    const button = action?.kind === "install" && action.command ? (
      <ChatHostInstallAction command={action.command} label={action.label} />
    ) : action && action.kind !== "back-to-chat" ? (
      <button
        type="button"
        data-host-action=""
        onClick={() => void (action.kind === "check-host" ? checkChatHostAgain() : retryChatHost())}
        className={settingsButtonClass("secondary", "py-0.5")}
      >
        {action.label}
      </button>
    ) : null;
    const text = view.message ?? (delayedShown ? view.delayed?.text ?? null : null);

    return (
      <div ref={ref} tabIndex={-1} aria-label="Chat host" role="group" className="outline-none">
        {checking && text ? (
          <PhoneBusyText busy>{text}</PhoneBusyText>
        ) : text ? (
          <PhoneStatusText tone={view.icon === "error" ? "danger" : "neutral"} action={button}>
            {text}
          </PhoneStatusText>
        ) : view.announcement ? (
          <span role="status" className="sr-only">{view.announcement}</span>
        ) : null}
        {view.progress ? (
          <ChatHostDownloadProgress progress={view.progress} label="Chat host install progress" className="mt-2" />
        ) : null}
      </div>
    );
  },
);
