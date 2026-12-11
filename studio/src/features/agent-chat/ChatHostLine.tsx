import { useRef } from "react";
import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { checkChatHostFor } from "./chatHostInstall";
import {
  retryChatHost,
  useChatHostCheckTimedOut,
  useChatHostStatus,
} from "./chatHostStatus";
import { ChatHostReinstallConfirm } from "./ChatHostReinstallConfirm";
import { ChatStateIcon } from "./ChatStateIcon";
import { chatTabStateView, hostedChatTabState } from "./chatTabStates";
import { useInstallFocus } from "./useInstallFocus";
import { checkChatDevice, useChatServerAnswer } from "./server-mode/chatServerStore";

export const CHAT_HOST_READY = "Chat host ready";

/**
 * The chat host's own state under an installed or external install line
 * (or, in an attached launch, wherever Settings shows T3 Code's state):
 * Starting, Ready, or the host's failure with its next step. The words are
 * the hosted chat body's (chatTabStates), so the two never disagree. When
 * macOS would not run the managed copy, the line offers the Reinstall its
 * sentence names. When Retry goes away (Starting), the keyboard waits on the
 * line and moves on to the next Retry.
 */
export function ChatHostLine({ install }: { install: ChatHostInstallStatus | null }) {
  const host = useChatHostStatus();
  const checkTimedOut = useChatHostCheckTimedOut();
  const builtIn = useChatServerAnswer()?.environments?.find((device) => device.kind === "builtIn");
  const hosted = hostedChatTabState(builtIn?.status ?? host, "live", { checkTimedOut, install });
  const view = chatTabStateView(hosted.state, hosted.reason, { install });
  const ready = hosted.state === "live";
  const text = ready
    ? CHAT_HOST_READY
    : view.message ?? view.delayed?.text ?? view.announcement ?? "";
  const action = view.action;
  const icon = view.icon === "error" || view.icon === "warning" ? view.icon : null;
  const root = useRef<HTMLDivElement>(null);
  const line = useRef<HTMLParagraphElement>(null);
  const focus = useInstallFocus({
    stateKey: `${hosted.state}:${hosted.reason ?? ""}`,
    fallback: () => line.current,
    main: () => root.current?.querySelector<HTMLElement>("[data-host-line-action]") ?? null,
  });
  const reinstall = install?.state === "installed" && hosted.state === "host-failed" && hosted.reason === "spawnFailed";
  return (
    <div
      ref={root}
      className="mt-3 flex flex-wrap items-center gap-3"
      onFocus={focus.onFocus}
      onBlur={focus.onBlur}
      onKeyDown={focus.onKeyDown}
    >
      <p
        ref={line}
        tabIndex={-1}
        role={icon === "error" ? "alert" : "status"}
        data-testid="chat-host-line"
        data-state={hosted.state}
        className={`flex items-start gap-2 text-sm outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent ${
          ready ? "text-lifecycle-success" : icon === "error" ? "text-lifecycle-danger" : "text-text-muted"
        }`}
      >
        {icon ? <ChatStateIcon kind={icon} /> : null}
        <span>{text}</span>
      </p>
      {action && (action.kind === "retry-host" || action.kind === "check-host") ? (
        <button
          type="button"
          data-host-line-action=""
          onClick={() => {
            if (builtIn) void checkChatDevice();
            else void (action.kind === "retry-host" ? retryChatHost() : checkChatHostFor(install));
          }}
          className={settingsButtonClass("secondary", "py-0.5")}
        >
          {action.label}
        </button>
      ) : null}
      {reinstall ? <ChatHostReinstallConfirm install={install} /> : null}
    </div>
  );
}
