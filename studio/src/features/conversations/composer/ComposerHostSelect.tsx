import { useId } from "react";
import type { RunHost } from "../../agents/terminal";
import { ChatHostInstallNote, installBlocksChat } from "../../agent-chat";
import type { ChatHostInstallStatus } from "../../../runtime/chatHostInstallPayload";
import { SegmentedControl, type SegmentedOption } from "../../../shared/ui/SegmentedControl";
import type { ComposerHostChoice } from "./conversationComposerStore";

export const CHAT_HOST_NOT_RUNNING_NOTE = "Chat host is not running";

function hostName(host: RunHost): string {
  return host === "t3_thread" ? "Chat" : "Terminal";
}

/**
 * Default (naming the saved host), Terminal or Chat. Chat stays selectable
 * whatever the chat host is doing; when Chat would be used and the host is
 * not running, a visible note says so and describes the group. While the
 * chat host is not installed and usable, the note is the install's own: its
 * sentence and main button, its progress, or Retry and Open Settings (D-44).
 */
export function ComposerHostSelect({
  choice,
  onChange,
  defaultHost,
  chatUnavailable,
  install = null,
  busy,
}: {
  choice: ComposerHostChoice;
  onChange: (choice: ComposerHostChoice) => void;
  /** `undefined` while the saved setting loads. */
  defaultHost: RunHost | undefined;
  chatUnavailable: boolean;
  /** The chat host's install status; null where none is known (browser). */
  install?: ChatHostInstallStatus | null;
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
      ) : showNote ? (
        <span id={noteId} className="min-w-0 text-xs text-lifecycle-attention">
          {CHAT_HOST_NOT_RUNNING_NOTE}
        </span>
      ) : null}
    </>
  );
}
