import { useState, type Ref } from "react";
import { settingsButtonClass } from "../../../shared/ui/SettingsPrimitives";
import { SERVER_COPY } from "./chatServerCopy";
import { checkChatServerAgain, loadChatServer } from "./chatServerStore";
import type { ServerLine } from "./chatServerView";
import { ChatServerNotice } from "./ChatServerNotice";

/**
 * The block's main line, always mounted so each change is announced, with
 * Check again where the host is unreached or changed, and Retry after a
 * read the page could not use.
 */
export function ChatServerStatusLine({
  line,
  focusRef,
  checkAgain,
  retry,
}: {
  line: ServerLine | null;
  focusRef: Ref<HTMLDivElement>;
  checkAgain: boolean;
  retry: boolean;
}) {
  const [checking, setChecking] = useState(false);

  async function check(): Promise<void> {
    if (checking) return;
    setChecking(true);
    await checkChatServerAgain();
    setChecking(false);
  }

  return (
    <div className="mt-2 flex flex-wrap items-start gap-3">
      <ChatServerNotice
        focusRef={focusRef}
        testId="chat-server-status"
        text={line?.text ?? ""}
        tone={line?.tone ?? "neutral"}
        className="flex-1"
      />
      {checkAgain ? (
        <button
          type="button"
          aria-disabled={checking || undefined}
          onClick={() => void check()}
          className={settingsButtonClass("secondary", "py-0.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-40")}
        >
          {checking ? SERVER_COPY.checking : SERVER_COPY.checkAgain}
        </button>
      ) : null}
      {retry ? (
        <button
          type="button"
          onClick={() => void loadChatServer()}
          className={settingsButtonClass("secondary", "py-0.5")}
        >
          {SERVER_COPY.retry}
        </button>
      ) : null}
    </div>
  );
}
