import { useEffect, useId, useRef, useState } from "react";
import type { ChatServerRefusal } from "../../../runtime/chatServerPayload";
import { ConfirmStrip } from "../../../shared/ui/ConfirmStrip";
import { settingsButtonClass } from "../../../shared/ui/SettingsPrimitives";
import { SERVER_COPY, refusalSentence } from "./chatServerCopy";
import { disconnectChatServer } from "./chatServerStore";
import { ChatServerNotice } from "./ChatServerNotice";

/**
 * Disconnect, asked in place: Disconnect (danger) and Keep, focus on Keep,
 * Escape keeps. Keep and a refusal return focus to Disconnect; a refusal
 * is shown beside it.
 */
export function ChatServerDisconnect({ onDisconnected, environmentId }: { onDisconnected: () => void; environmentId?: string }) {
  const noticeId = useId();
  const button = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<ChatServerRefusal | null>(null);

  useEffect(() => {
    if (asking || !restoreFocus.current) return;
    restoreFocus.current = false;
    button.current?.focus();
  }, [asking]);

  function keep(): void {
    restoreFocus.current = true;
    setAsking(false);
  }

  async function confirm(): Promise<void> {
    setBusy(true);
    setRefusal(null);
    const refused = await disconnectChatServer(environmentId);
    setBusy(false);
    if (refused) {
      setRefusal(refused);
      keep();
      return;
    }
    onDisconnected();
  }

  return (
    <div className="mt-3 flex flex-col gap-2">
      {asking ? (
        <ConfirmStrip
          question={SERVER_COPY.disconnectQuestion}
          confirmLabel={SERVER_COPY.disconnect}
          keepLabel={SERVER_COPY.keep}
          busy={busy}
          onConfirm={() => void confirm()}
          onKeep={keep}
        />
      ) : (
        <div>
          <button
            ref={button}
            type="button"
            aria-describedby={noticeId}
            onClick={() => {
              setRefusal(null);
              setAsking(true);
            }}
            className={settingsButtonClass("danger")}
          >
            {SERVER_COPY.disconnect}
          </button>
        </div>
      )}
      <ChatServerNotice
        id={noticeId}
        testId="chat-server-disconnect-notice"
        text={refusal ? refusalSentence(refusal) : ""}
        tone="error"
      />
    </div>
  );
}
