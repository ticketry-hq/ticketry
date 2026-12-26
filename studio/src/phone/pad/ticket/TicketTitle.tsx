import { useEffect, useLayoutEffect, useRef, useState } from "react";

import type { PhoneTicket } from "../../data/phoneData";
import { IdeaIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { usePadData } from "../data/padData";
import { hasChanges, useTextDraft } from "../editor/useTextDraft";
import { titleDraftKey } from "./draftKeys";

/** The ticket's name, and the box to change it. A name typed and not saved is still there later. */
export function TicketTitle({ ticket }: { ticket: PhoneTicket }) {
  const { rename } = usePadData().ticket;
  const { locked, say, sayProblem } = usePhoneShell();
  const [draft, setDraft, settle] = useTextDraft(titleDraftKey(ticket.id));
  const [opened, setOpened] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const pencil = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  useEffect(() => {
    if (opened) field.current?.select();
  }, [opened]);

  const editing = opened || hasChanges(draft);
  // The pencil is back only once the box is gone, however long that takes to draw.
  const closing = useRef(false);
  useLayoutEffect(() => {
    if (editing || !closing.current) return;
    closing.current = false;
    pencil.current?.focus();
  }, [editing]);

  if (!editing) {
    return (
      <div className="title-line">
        <h1>{ticket.name}</h1>
        <button
          ref={pencil}
          type="button"
          className="title-edit"
          aria-label="Edit title"
          disabled={locked}
          onClick={() => setOpened(true)}
        >
          <IdeaIcon />
        </button>
      </div>
    );
  }

  const text = draft?.text ?? ticket.name;
  const name = text.trim();
  const macMoved = !!draft && draft.startedFrom !== ticket.name;
  const close = () => {
    closing.current = true;
    setDraft(null);
    setOpened(false);
    setProblem(null);
  };
  const save = async () => {
    if (busy || locked || !name) return;
    if (name === ticket.name) {
      close();
      return;
    }
    setBusy(true);
    setProblem(null);
    const result = await rename({ ticketId: ticket.id, name });
    if (result.ok) {
      say("Title saved");
      // Another title may have been typed since this box was closed and opened again.
      const isAll = settle({ sent: text });
      if (!mounted.current) return;
      setBusy(false);
      if (isAll) close();
      return;
    }
    if (!mounted.current) {
      sayProblem(`${ticket.key}: ${result.message} Your title is kept.`);
      return;
    }
    setBusy(false);
    setProblem(result.message);
  };

  return (
    <form
      className="title-form"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        // Only this box closes, not what lies under it.
        event.preventDefault();
        event.stopPropagation();
        if (!busy) close();
      }}
    >
      <input
        ref={field}
        type="text"
        aria-label="Title"
        autoFocus={opened}
        autoComplete="off"
        enterKeyHint="done"
        readOnly={busy}
        value={text}
        onChange={(event) =>
          setDraft({ text: event.target.value, startedFrom: draft?.startedFrom ?? ticket.name, version: null })}
      />
      <button type="submit" className="tool primary" disabled={busy || locked || !name}>
        {busy ? "Saving…" : problem ? "Try again" : "Save"}
      </button>
      <button type="button" className="tool" disabled={busy} onClick={close}>Cancel</button>
      {macMoved && <p className="warn">On your Mac it is now “{ticket.name}”. Save keeps yours.</p>}
      {problem && <p className="problem" role="alert">{problem}</p>}
    </form>
  );
}
