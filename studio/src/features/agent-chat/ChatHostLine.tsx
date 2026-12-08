import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import {
  checkChatHostAgain,
  retryChatHost,
  useChatHostCheckTimedOut,
  useChatHostStatus,
} from "./chatHostStatus";
import { ChatStateIcon } from "./ChatStateIcon";
import { chatTabStateView, hostedChatTabState } from "./chatTabStates";

export const CHAT_HOST_READY = "Chat host ready";

/**
 * The chat host's own state under an installed or external install line:
 * Starting, Ready, or the host's failure with its next step. The words are
 * the hosted chat body's (chatTabStates), so the two never disagree.
 */
export function ChatHostLine({ install }: { install: ChatHostInstallStatus | null }) {
  const host = useChatHostStatus();
  const checkTimedOut = useChatHostCheckTimedOut();
  const hosted = hostedChatTabState(host, "live", { checkTimedOut, install });
  const view = chatTabStateView(hosted.state, hosted.reason, { install });
  const ready = hosted.state === "live";
  const text = ready
    ? CHAT_HOST_READY
    : view.message ?? view.delayed?.text ?? view.announcement ?? "";
  const action = view.action;
  const icon = view.icon === "error" || view.icon === "warning" ? view.icon : null;
  return (
    <div className="mt-3 flex flex-wrap items-center gap-3">
      <p
        role={icon === "error" ? "alert" : "status"}
        data-testid="chat-host-line"
        data-state={hosted.state}
        className={`flex items-start gap-2 text-sm ${
          ready ? "text-lifecycle-success" : icon === "error" ? "text-lifecycle-danger" : "text-text-muted"
        }`}
      >
        {icon ? <ChatStateIcon kind={icon} /> : null}
        <span>{text}</span>
      </p>
      {action && (action.kind === "retry-host" || action.kind === "check-host") ? (
        <button
          type="button"
          onClick={() => void (action.kind === "retry-host" ? retryChatHost() : checkChatHostAgain())}
          className={settingsButtonClass("secondary", "py-0.5")}
        >
          {action.label}
        </button>
      ) : null}
    </div>
  );
}
