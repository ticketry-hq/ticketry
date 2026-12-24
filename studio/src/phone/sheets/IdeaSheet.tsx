import { useLayoutEffect, useRef, useSyncExternalStore } from "react";

import { usePhoneData } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import { EMPTY_IDEA, type IdeaDraft } from "../parts/unsentText";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function IdeaSheet({ moduleInView }: { moduleInView: string | null }) {
  const { actions } = usePhoneData();
  const { board, locked, unsent, closeSheet, goHome, say } = usePhoneShell();
  const { idea } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const { busy, problem, run } = useSheetAction();
  const name = useRef<HTMLInputElement>(null);
  const chosen = useRef<HTMLButtonElement>(null);

  const known = (id: string | null) => (id && board.moduleById.has(id) ? id : null);
  const moduleId = known(idea.moduleId) ?? known(moduleInView) ?? board.modules[0]?.id ?? null;
  const module = moduleId ? board.moduleById.get(moduleId) : undefined;
  const edit = (change: Partial<IdeaDraft>) =>
    unsent.update((current) => ({ idea: { ...current.idea, ...change } }));

  useLayoutEffect(() => {
    chosen.current?.scrollIntoView?.({ block: "nearest" });
  }, []);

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
          onChange={(event) => edit({ name: event.target.value })}
        />
        <textarea
          rows={3}
          aria-label="Details"
          placeholder="Details (optional)"
          readOnly={busy}
          value={idea.description}
          onChange={(event) => edit({ description: event.target.value })}
        />
        <div className="modules" role="group" aria-label="Module">
          {board.modules.map((option) => (
            <button
              key={option.id}
              ref={option.id === moduleId ? chosen : undefined}
              type="button"
              className="opt"
              aria-pressed={option.id === moduleId}
              disabled={busy}
              onClick={() => edit({ moduleId: option.id })}
            >
              {option.name}
            </button>
          ))}
        </div>
        {!module && <p className="warn">Add a module in Ticketry on your Mac first.</p>}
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
