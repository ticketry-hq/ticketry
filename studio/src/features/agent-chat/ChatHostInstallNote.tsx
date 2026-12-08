import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { CHECKING_SENTENCE, installCopyFor } from "./chatHostInstallCopy";
import { ChatHostInstallAction } from "./ChatHostInstallAction";
import { LiveStatusText } from "./LiveStatusText";

/**
 * The composer's note when Chat would be used but the chat host is not
 * installed and usable: the install's own sentence and main button, the
 * progress note while it works, or "download failed" with Retry and Open
 * Settings. Renders nothing for installed, external and attached, where the host's own
 * note applies.
 */
export function ChatHostInstallNote({
  status,
  id,
}: {
  status: ChatHostInstallStatus;
  id?: string;
}) {
  if (
    status.state === "installed" || status.state === "external"
    || status.state === "attached" || status.state === "unsupported"
  ) {
    return null;
  }
  const copy = installCopyFor(status);
  const checking = status.state === "checking";
  const working = checking || copy.working;
  const failed = status.state === "failed";
  const main = working ? null : copy.actions[0];
  const text = checking ? CHECKING_SENTENCE : working || failed ? copy.note : copy.sentence;
  // One root and one text span for every state, so the live regions inside
  // stay mounted from one state to the next (a failure is read out).
  return (
    <span id={id} data-testid="chat-host-install-note" className="inline-flex min-w-0 flex-wrap items-center gap-2">
      <span className={`min-w-0 text-xs ${failed ? "text-lifecycle-danger" : "text-lifecycle-attention"}`}>
        {failed ? <span aria-hidden="true">! </span> : null}
        <LiveStatusText text={text} live={copy.live} alert={failed} />
      </span>
      {failed ? (
        <ChatHostInstallAction command="install" label="Retry" openSettings />
      ) : main ? (
        <ChatHostInstallAction command={main.command} label={main.label} />
      ) : null}
    </span>
  );
}
