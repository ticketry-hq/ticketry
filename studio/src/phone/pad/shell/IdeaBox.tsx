import { useState, useSyncExternalStore } from "react";

import { usePhoneData, type PhoneModule } from "../../data/phoneData";
import { submitOnCommandReturn } from "../../parts/commandReturn";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { EMPTY_IDEA } from "../../parts/unsentText";
import { usePadShell } from "./padShellContext";

/** Type and press Return: the idea is saved to this module and opens. It is the phone's own kept draft. */
export function IdeaBox({ module }: { module: PhoneModule }) {
  const { actions } = usePhoneData();
  const { locked, unsent, say, sayProblem } = usePhoneShell();
  const { pick } = usePadShell();
  const { idea } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const [busy, setBusy] = useState(false);
  const name = idea.name.trim();

  const save = async () => {
    if (!name || busy || locked) return;
    setBusy(true);
    const result = await actions.captureIdea({
      moduleId: module.id,
      name,
      description: idea.description.trim(),
    });
    setBusy(false);
    if (!result.ok) {
      // The words stay in the box, and the same words can never make a second ticket.
      sayProblem(`New idea: ${result.message}`);
      return;
    }
    if (unsent.read().idea.name.trim() === name) unsent.update(() => ({ idea: EMPTY_IDEA }));
    say(`Saved to ${module.name}`);
    pick({ screen: "ticket", ticketId: result.value.ticketId });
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
          unsent.update((current) => ({ idea: { ...current.idea, name: event.target.value } }))}
      />
      {name && (
        <button type="submit" className="btn" disabled={busy || locked}>
          {busy ? "Saving…" : "Save"}
        </button>
      )}
    </form>
  );
}
