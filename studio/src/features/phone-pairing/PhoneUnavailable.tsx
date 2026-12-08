import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { chatTabStateView, installBlocksChat, useChatHostInstall } from "../agent-chat";
import { loadPhoneAccess } from "./phoneAccessStore";
import { PhoneHostBlock } from "./PhoneHostBlock";
import { PhoneStatusText, type PhoneTone } from "./PhoneStatusMarks";
import { noChatHostCopy, PHONE_COPY, phoneFailureCopy } from "./phonePairingCopy";

const NO_HOST_PREFIX = "noChatHost.";

const NO_HOST_TONE: Record<string, PhoneTone> = {
  configInvalid: "danger",
  stopping: "neutral",
};

/** The chat host is still starting: the chat tab's Checking line. */
export function PhoneChecking() {
  return (
    <div aria-busy="true" className="flex flex-col gap-3">
      <PhoneHostBlock view={chatTabStateView("host-checking")} checking />
      <div aria-hidden="true" className="flex flex-col gap-2">
        <div className="h-3 w-48 bg-pane-title" />
        <div className="h-8 w-96 max-w-full bg-pane-title" />
      </div>
    </div>
  );
}

/**
 * A read the panel cannot build on: a build without chat, no chat host on
 * this Mac (D-73) or a refused read. Null when the code is none of those.
 * The panel shows Checking for a first `notStarted`; here it reads as not set up.
 */
export function PhoneUnavailable({ code }: { code: string }) {
  const install = useChatHostInstall();
  if (code === "chatNotBuilt") {
    return <p className="text-sm text-text-secondary">{PHONE_COPY.chatNotBuilt}</p>;
  }
  if (code.startsWith(NO_HOST_PREFIX)) {
    const reason = code.slice(NO_HOST_PREFIX.length);
    const sentence = noChatHostCopy(reason);
    if (!sentence) {
      // Not set up: the install state, with its Download action, when it is the cause (Phase 5).
      const state = installBlocksChat(install) ? "host-install" : "host-off";
      return <PhoneHostBlock view={chatTabStateView(state, null, { install })} />;
    }
    return (
      <PhoneStatusText tone={NO_HOST_TONE[reason] ?? "neutral"} live={false}>{sentence}</PhoneStatusText>
    );
  }
  return (
    <PhoneStatusText
      tone="danger"
      action={(
        <button type="button" onClick={() => void loadPhoneAccess()} className={settingsButtonClass("secondary", "py-0.5")}>
          {PHONE_COPY.retry}
        </button>
      )}
    >
      {PHONE_COPY.overviewFailed} {phoneFailureCopy(code)}
    </PhoneStatusText>
  );
}
