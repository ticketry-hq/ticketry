import { useId } from "react";
import type { RunHost } from "../../agents/terminal";
import {
  attachedHostNeedsSettings,
  attachedHostSentence,
  CHAT_NOTE_BUTTON_CLASS,
  ChatHostInstallNote,
  checkAttachedChatHost,
  installBlocksChat,
  isAttachedLaunch,
} from "../../agent-chat";
import type { ChatHostStatus } from "../../../runtime";
import type { ChatHostInstallStatus } from "../../../runtime/chatHostInstallPayload";
import { useModalStore } from "../../../shared/modal/modalStore";
import { SegmentedControl, type SegmentedOption } from "../../../shared/ui/SegmentedControl";
import type { ComposerHostChoice } from "./conversationComposerStore";

export const CHAT_HOST_NOT_RUNNING_NOTE = "Chat host is not running";
export const T3_CODE_CONNECTING_NOTE = "Connecting to T3 Code…";

const NOTE_CLASS = "min-w-0 text-xs text-lifecycle-attention";

/**
 * An attached launch's note (the person's own T3 Code): what T3 Code is
 * doing and its one way out. Check again polls T3 Code once; a sign-in or
 * server change is settled in Settings, so that note opens Settings.
 * Ticketry never restarts T3 Code, so nothing here says Restart.
 */
function AttachedHostNote({ id, host }: { id: string; host: Pick<ChatHostStatus, "state" | "reason"> }) {
  if (host.state === "starting") {
    return <span id={id} className={NOTE_CLASS}>{T3_CODE_CONNECTING_NOTE}</span>;
  }
  const settings = attachedHostNeedsSettings(host);
  return (
    <span id={id} data-testid="t3-code-note" className="inline-flex min-w-0 flex-wrap items-center gap-2">
      <span className={NOTE_CLASS}>
        <span aria-hidden="true">! </span>
        {attachedHostSentence(host)}
      </span>
      <button
        type="button"
        onClick={() => (settings
          ? useModalStore.getState().openSettingsAt("instant")
          : void checkAttachedChatHost())}
        className={CHAT_NOTE_BUTTON_CLASS}
      >
        {settings ? "Open Settings" : "Check again"}
      </button>
    </span>
  );
}

function hostName(host: RunHost): string {
  return host === "t3_thread" ? "Chat" : "Terminal";
}

/**
 * Default (naming the saved host), Terminal or Chat. Chat stays selectable
 * whatever the chat host is doing; when Chat would be used and the host is
 * not running, a visible note says so and describes the group. While the
 * chat host is not installed and usable, the note is the install's own: its
 * sentence and main button, its progress, or Retry and Open Settings (D-44).
 * In an attached launch the note names T3 Code and offers Check again.
 */
export function ComposerHostSelect({
  choice,
  onChange,
  defaultHost,
  chatUnavailable,
  install = null,
  host = null,
  busy,
}: {
  choice: ComposerHostChoice;
  onChange: (choice: ComposerHostChoice) => void;
  /** `undefined` while the saved setting loads. */
  defaultHost: RunHost | undefined;
  chatUnavailable: boolean;
  /** The chat host's install status; null where none is known (browser). */
  install?: ChatHostInstallStatus | null;
  /** The chat host's status, for an attached launch's note; null where none is known. */
  host?: Pick<ChatHostStatus, "state" | "reason"> | null;
  /** A chat start is in flight: the choice is held, focus stays put. */
  busy: boolean;
}) {
  const noteId = useId();
  const resolved = choice === "default" ? defaultHost : choice;
  const showNote = chatUnavailable && resolved === "t3_thread";
  const options: readonly SegmentedOption<ComposerHostChoice>[] = [
    {
      value: "default",
      label: defaultHost ? `Default (${hostName(defaultHost)})` : "Default",
    },
    { value: "terminal", label: "Terminal" },
    { value: "t3_thread", label: "Chat" },
  ];
  return (
    <>
      <SegmentedControl
        size="compact"
        label="Where the conversation runs"
        options={options}
        value={choice}
        onChange={onChange}
        busy={busy}
        describedBy={showNote ? noteId : undefined}
      />
      {showNote && installBlocksChat(install) ? (
        <ChatHostInstallNote id={noteId} status={install} />
      ) : showNote && isAttachedLaunch(install) && host ? (
        <AttachedHostNote id={noteId} host={host} />
      ) : showNote ? (
        <span id={noteId} className="min-w-0 text-xs text-lifecycle-attention">
          {CHAT_HOST_NOT_RUNNING_NOTE}
        </span>
      ) : null}
    </>
  );
}
