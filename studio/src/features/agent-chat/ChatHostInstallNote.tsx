import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { CHECKING_SENTENCE, installCopyFor } from "./chatHostInstallCopy";
import { ChatHostInstallAction } from "./ChatHostInstallAction";

/**
 * The composer's note when Chat would be used but the chat host is not
 * installed and usable: the install's own sentence and main button, the
 * progress note while it works, or "download failed" with Retry and Open
 * Settings. Renders nothing for installed and external, where the host's own
 * note applies.
 */
export function ChatHostInstallNote({
  status,
  id,
}: {
  status: ChatHostInstallStatus;
  id?: string;
}) {
  if (status.state === "installed" || status.state === "external" || status.state === "unsupported") {
    return null;
  }
  const copy = installCopyFor(status);
  const textClass = "min-w-0 text-xs text-lifecycle-attention";
  if (status.state === "checking" || copy.working) {
    return (
      <span id={id} role="status" data-testid="chat-host-install-note" className={textClass}>
        {status.state === "checking" ? CHECKING_SENTENCE : copy.note}
      </span>
    );
  }
  const main = copy.actions[0];
  const failed = status.state === "failed";
  return (
    <span id={id} data-testid="chat-host-install-note" className="inline-flex min-w-0 flex-wrap items-center gap-2">
      <span role={failed ? "alert" : undefined} className={failed ? "text-xs text-lifecycle-danger" : textClass}>
        {failed ? <span aria-hidden="true">! </span> : null}
        {failed ? copy.note : copy.sentence}
      </span>
      {failed ? (
        <ChatHostInstallAction command="install" label="Retry" openSettings />
      ) : main ? (
        <ChatHostInstallAction command={main.command} label={main.label} />
      ) : null}
    </span>
  );
}
