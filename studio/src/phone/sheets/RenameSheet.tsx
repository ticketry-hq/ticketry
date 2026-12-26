import { useRef, useState } from "react";

import { usePhoneData, type PhoneConversation } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function RenameSheet({ conversation }: { conversation: PhoneConversation }) {
  const { actions } = usePhoneData();
  const { locked, closeSheet, say } = usePhoneShell();
  const [name, setName] = useState(conversation.title);
  const { busy, problem, run } = useSheetAction();
  const field = useRef<HTMLInputElement>(null);
  const title = name.trim();
  const unchanged = title === conversation.title;
  const save = () => {
    if (!title || unchanged) return;
    void run("Rename", actions.renameConversation({ runId: conversation.id, title }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      say("Renamed");
    });
  };
  return (
    <Sheet label="Rename conversation" focusFirst={field}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <h2 className="sheet-title">Rename conversation</h2>
        <input
          ref={field}
          type="text"
          aria-label="Name"
          autoComplete="off"
          enterKeyHint="done"
          readOnly={busy}
          value={name}
          onFocus={(event) => event.target.select()}
          onChange={(event) => setName(event.target.value)}
        />
        {problem && <p className="problem">{problem}</p>}
        <button type="submit" className="btn" disabled={busy || locked || !title || unchanged}>
          {busy ? "Saving…" : problem ? "Try again" : "Save"}
        </button>
      </form>
    </Sheet>
  );
}
