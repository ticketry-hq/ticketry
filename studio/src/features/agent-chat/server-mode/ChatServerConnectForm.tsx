import { useId, useRef, useState, type FormEvent } from "react";
import type { ChatServerRefusal } from "../../../runtime/chatServerPayload";
import { SETTINGS_FIELD_CLASS, settingsButtonClass } from "../../../shared/ui/SettingsPrimitives";
import { LINK_REFUSALS, SERVER_COPY, SPENT_LINK_REFUSALS, refusalSentence } from "./chatServerCopy";
import { connectChatServer } from "./chatServerStore";
import { ChatServerNotice } from "./ChatServerNotice";

/**
 * The three steps and the Pairing link field. The link lives only in this
 * field's state: it is sent once by Connect, cleared when it signed in or
 * was spent, and never stored or logged. A refusal about the link itself
 * returns focus to the field.
 */
export function ChatServerConnectForm({ onConnected, onCancel }: { onConnected: () => void; onCancel?: () => void }) {
  const fieldId = useId();
  const stepsId = useId();
  const noticeId = useId();
  const field = useRef<HTMLInputElement>(null);
  const [link, setLink] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [refusal, setRefusal] = useState<ChatServerRefusal | null>(null);
  const pasted = link.trim();

  async function submit(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    if (connecting || pasted === "") return;
    setConnecting(true);
    setRefusal(null);
    const refused = await connectChatServer(pasted);
    setConnecting(false);
    if (!refused) {
      setLink("");
      onConnected();
      return;
    }
    setRefusal(refused);
    if (SPENT_LINK_REFUSALS.has(refused.refused)) setLink("");
    if (LINK_REFUSALS.has(refused.refused)) field.current?.focus();
  }

  const linkRefused = refusal !== null && LINK_REFUSALS.has(refusal.refused);
  const notice = connecting ? SERVER_COPY.connectingSentence : refusal ? refusalSentence(refusal) : "";
  return (
    <form
      noValidate
      aria-busy={connecting || undefined}
      data-testid="chat-server-connect-form"
      onSubmit={(event) => void submit(event)}
      className="mt-3 flex flex-col gap-2"
    >
      <ol id={stepsId} className="list-decimal space-y-1 pl-5 text-sm text-text-primary">
        {SERVER_COPY.connectSteps.map((step) => (
          <li key={step}>{step}</li>
        ))}
      </ol>
      <label htmlFor={fieldId} className="text-sm font-medium text-text-primary">
        {SERVER_COPY.pairingLink}
      </label>
      <div className="flex flex-wrap items-center gap-2">
        <input
          ref={field}
          autoFocus={onCancel !== undefined}
          id={fieldId}
          type="text"
          name="t3-pairing-link"
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          value={link}
          onChange={(event) => setLink(event.target.value)}
          aria-invalid={linkRefused || undefined}
          aria-describedby={`${stepsId} ${noticeId}`}
          className={`${SETTINGS_FIELD_CLASS} min-w-[16rem] flex-1`}
        />
        <button
          type="submit"
          disabled={pasted === ""}
          aria-disabled={connecting || undefined}
          className={settingsButtonClass("primary", "aria-disabled:cursor-not-allowed aria-disabled:opacity-40")}
        >
          {connecting ? SERVER_COPY.connecting : SERVER_COPY.connect}
        </button>
        {onCancel ? (
          <button type="button" disabled={connecting} onClick={onCancel} className={settingsButtonClass("secondary")}>
            Cancel
          </button>
        ) : null}
      </div>
      <ChatServerNotice
        id={noticeId}
        testId="chat-server-connect-notice"
        text={notice}
        tone={refusal ? "error" : "neutral"}
      />
    </form>
  );
}
