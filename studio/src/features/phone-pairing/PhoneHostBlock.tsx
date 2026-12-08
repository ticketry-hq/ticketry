import { forwardRef, useEffect, useRef, useState, type ForwardedRef } from "react";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import {
  ChatHostDownloadProgress,
  ChatHostInstallAction,
  checkChatHostAgain,
  LiveStatusText,
  retryChatHost,
  useInstallFocus,
  type ChatTabStateView,
} from "../agent-chat";
import { PhoneBusyText, PhoneStatusText, type PhoneTone } from "./PhoneStatusMarks";

const VIEW_TONE: Record<NonNullable<ChatTabStateView["icon"]>, PhoneTone> = {
  error: "danger",
  warning: "attention",
  ended: "neutral",
};

function setRef<T>(ref: ForwardedRef<T>, value: T | null) {
  if (typeof ref === "function") ref(value);
  else if (ref) ref.current = value;
}

/**
 * The chat host's state, drawn from the chat tab's own view (D-67): the same
 * message, delayed text, icon and action, so the two never disagree. While
 * the install's numbers tick only their stable part is announced; when the
 * clicked button goes away the keyboard waits on the block, then moves on to
 * the next state's button.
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
    const block = useRef<HTMLDivElement | null>(null);
    const focus = useInstallFocus({
      stateKey: `${view.icon ?? ""}|${action?.kind ?? ""}|${action?.label ?? ""}|${view.progress ? "progress" : ""}`,
      fallback: () => block.current,
      main: () => block.current?.querySelector<HTMLElement>("button") ?? null,
    });

    return (
      <div
        ref={(element) => {
          block.current = element;
          setRef(ref, element);
        }}
        tabIndex={-1}
        aria-label="Chat host"
        role="group"
        className="outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent"
        onFocus={focus.onFocus}
        onBlur={focus.onBlur}
        onKeyDown={focus.onKeyDown}
      >
        {checking && text ? (
          <PhoneBusyText busy>{text}</PhoneBusyText>
        ) : text ? (
          // The regions live inside, so they stay mounted from state to state
          // (a failure after a download is read out) and skip ticking numbers.
          <PhoneStatusText tone={view.icon ? VIEW_TONE[view.icon] : "neutral"} action={button} live={false}>
            <LiveStatusText
              text={text}
              live={view.progress ? view.announcement : null}
              alert={view.icon === "error"}
            />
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
