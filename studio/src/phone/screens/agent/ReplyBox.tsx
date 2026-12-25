import { useLayoutEffect, useRef, useSyncExternalStore } from "react";

import { isScreenKeyboardUp } from "../../parts/aboveKeyboard";
import { isIpad } from "../../parts/device";
import { SendIcon, StopIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";

const TALLEST_PX = 120;

/**
 * A keyboard on a desk sends with Return; one on the screen needs it for new
 * lines. An iPad can have either, and a trackpad there says nothing about it:
 * what counts is whether its own keyboard is up.
 */
function returnSends(): boolean {
  if (isIpad()) return !isScreenKeyboardUp();
  return window.matchMedia?.("(pointer: fine)").matches ?? false;
}

/** One box for a message or a typed answer. Its button stops the agent until there is text to send. */
export function ReplyBox({
  draftKey,
  label,
  placeholder,
  note,
  canStop,
  ready,
  onSend,
  onStop,
}: {
  /** The {@link subjectKey} an unsent reply is kept under. */
  draftKey: string;
  label: string;
  placeholder: string;
  /** What the text will be sent as, when that is not plain from the box. */
  note?: string;
  /** The agent is busy, so an empty box offers Stop. */
  canStop: boolean;
  /** False while there is nothing to send to, such as a chat still opening. */
  ready: boolean;
  onSend: (text: string) => void;
  onStop: () => void;
}) {
  const { locked, unsent } = usePhoneShell();
  const draft = useSyncExternalStore(unsent.subscribe, () => unsent.read().replies[draftKey] ?? "");
  const box = useRef<HTMLTextAreaElement>(null);
  const text = draft.trim();

  const keep = (value: string) =>
    unsent.update(({ replies: { [draftKey]: _, ...others } }) => ({
      replies: value ? { ...others, [draftKey]: value } : others,
    }));
  const send = () => {
    if (!text || !ready || locked) return;
    keep("");
    onSend(text);
  };

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    element.style.height = "";
    if (draft) element.style.height = `${Math.min(TALLEST_PX, element.scrollHeight)}px`;
  }, [draft]);

  return (
    <>
      {note && text && <p className="box-note">{note}</p>}
      <div className="box">
        <textarea
          ref={box}
          rows={1}
          aria-label={label}
          placeholder={locked ? "Your Mac is offline" : placeholder}
          disabled={locked}
          value={draft}
          onChange={(event) => keep(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            if (!event.metaKey && !returnSends()) return;
            event.preventDefault();
            send();
          }}
        />
        {canStop && !text ? (
          <button
            type="button"
            className="halt"
            aria-label="Stop agent"
            disabled={locked || !ready}
            onClick={onStop}
          >
            <StopIcon />
          </button>
        ) : (
          <button
            type="button"
            className="send"
            aria-label="Send"
            disabled={locked || !ready || !text}
            // Focus stays in the box, so a phone's keyboard does not close between messages.
            onMouseDown={(event) => event.preventDefault()}
            onClick={send}
          >
            <SendIcon />
          </button>
        )}
      </div>
    </>
  );
}
