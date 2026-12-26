import { useEffect, useRef, useState, useSyncExternalStore } from "react";

import { usePhoneData, type PhoneModule } from "../../data/phoneData";
import { submitOnCommandReturn } from "../../parts/commandReturn";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { EMPTY_IDEA } from "../../parts/unsentText";
import { usePadShell } from "./padShellContext";

/**
 * Type and press Return: the idea is saved to this module and opens. It is the
 * phone's own kept draft, so one begun in the full sheet keeps the module and
 * details given there, and says so.
 */
export function IdeaBox({ module }: { module: PhoneModule }) {
  const { actions } = usePhoneData();
  const { board, locked, unsent, say, sayProblem, showSheet, standing } = usePhoneShell();
  const { pick, openInModule } = usePadShell();
  const { idea } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const [busy, setBusy] = useState(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const name = idea.name.trim();
  const goesTo = (idea.moduleId && board.moduleById.get(idea.moduleId)) || module;
  const isElsewhere = goesTo.id !== module.id;
  const hasDetails = !!idea.description.trim();

  const save = async () => {
    if (!name || busy || locked) return;
    const isStillHere = standing();
    setBusy(true);
    const result = await actions.captureIdea({
      moduleId: goesTo.id,
      name,
      description: idea.description.trim(),
    });
    setBusy(false);
    if (!result.ok) {
      // The words stay in the box, and the same words can never make a second ticket.
      sayProblem(`New idea: ${result.message}`);
      return;
    }
    const kept = unsent.read().idea;
    if (kept.name === idea.name && kept.description === idea.description && kept.moduleId === idea.moduleId) {
      unsent.update(() => ({ idea: EMPTY_IDEA }));
    }
    const place = { screen: "ticket", ticketId: result.value.ticketId } as const;
    if (mounted.current && isStillHere() && !isElsewhere) {
      say(`Saved to ${goesTo.name}`);
      pick(place);
    } else {
      // The person has moved on, so the new ticket only offers itself.
      say(`Saved to ${goesTo.name}`, { label: "Open", run: () => openInModule(goesTo.id, place) });
    }
  };

  return (
    <form
      className="idea-box"
      onKeyDown={submitOnCommandReturn}
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <input
        type="text"
        aria-label="Capture an idea"
        placeholder={locked ? "Your Mac is offline" : "Capture an idea…"}
        autoComplete="off"
        enterKeyHint="done"
        readOnly={busy}
        value={idea.name}
        onChange={(event) =>
          unsent.update((current) => ({
            idea: {
              ...current.idea,
              name: event.target.value,
              // A new one is for the module being looked at, not for the last one chosen.
              moduleId: current.idea.name ? current.idea.moduleId : null,
            },
          }))}
      />
      {name && (
        <button type="submit" className="btn" disabled={busy || locked}>
          {busy ? "Saving…" : "Save"}
        </button>
      )}
      {name && (isElsewhere || hasDetails) && (
        <button type="button" className="inline idea-rest" onClick={() => showSheet({ kind: "idea" })}>
          Goes to {goesTo.name}{hasDetails ? ", with details" : ""}
        </button>
      )}
    </form>
  );
}
