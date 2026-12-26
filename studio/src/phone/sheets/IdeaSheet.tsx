import { useRef, useSyncExternalStore } from "react";

import { usePhoneData } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import { EMPTY_IDEA, type IdeaDraft } from "../parts/unsentText";
import { draftModule } from "./draftModule";
import { ModuleChoice } from "./ModuleChoice";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function IdeaSheet({ moduleInView }: { moduleInView: string | null }) {
  const { actions } = usePhoneData();
  const { board, locked, unsent, closeSheet, goHome, say } = usePhoneShell();
  const { idea } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const { busy, problem, run } = useSheetAction();
  const name = useRef<HTMLInputElement>(null);

  const moduleId = draftModule(board, { words: idea.name, moduleId: idea.moduleId, inView: moduleInView });
  const module = moduleId ? board.moduleById.get(moduleId) : undefined;
  const edit = (change: Partial<IdeaDraft>) =>
    unsent.update((current) => ({ idea: { ...current.idea, ...change } }));

  const save = () => {
    if (!module || !idea.name.trim()) return;
    const request = {
      moduleId: module.id,
      name: idea.name.trim(),
      description: idea.description.trim(),
    };
    void run("New idea", actions.captureIdea(request), (_, stillOpen) => {
      // Changed in a sheet opened again meanwhile, the draft is another idea.
      const { name: nameNow, description: detailsNow } = unsent.read().idea;
      if (nameNow.trim() === request.name && detailsNow.trim() === request.description) {
        unsent.update(() => ({ idea: EMPTY_IDEA }));
      }
      if (stillOpen) {
        closeSheet();
        goHome(module.id);
      }
      say(`Saved to ${module.name}`);
    });
  };

  return (
    <Sheet label="New idea" focusFirst={name}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <h2 className="sheet-title">New idea</h2>
        <input
          ref={name}
          type="text"
          aria-label="Idea"
          placeholder="What should happen?"
          autoComplete="off"
          enterKeyHint="done"
          readOnly={busy}
          value={idea.name}
          // Its words stay with the module they were written under, as a conversation's do.
          onChange={(event) => edit({ name: event.target.value, moduleId: moduleId ?? idea.moduleId })}
        />
        <textarea
          rows={3}
          aria-label="Details"
          placeholder="Details (optional)"
          readOnly={busy}
          value={idea.description}
          onChange={(event) => edit({ description: event.target.value })}
        />
        <ModuleChoice chosen={moduleId} busy={busy} onChoose={(id) => edit({ moduleId: id })} />
        {problem && <p className="problem">{problem}</p>}
        <button
          type="submit"
          className="btn"
          disabled={busy || locked || !module || !idea.name.trim()}
        >
          {busy ? "Saving…" : problem ? "Try again" : "Save to Ideas"}
        </button>
      </form>
    </Sheet>
  );
}
