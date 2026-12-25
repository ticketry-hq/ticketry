import { useMemo, useRef, useState } from "react";

import type { PhoneModule } from "../../data/phoneData";
import { moduleCounts, type ModuleCounts } from "../../parts/boardSelectors";
import { CloseIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { deviceWord } from "../../parts/device";
import { ToastPlace } from "../../parts/toast";
import { Sheet } from "../../sheets/Sheet";
import { usePadShell } from "./padShellContext";
import { WaitingCount } from "./WaitingCount";

/** Every module of the Mac, also those hidden there: what is open here, and what can be. */
export function ModulesPanel() {
  const { selectModule } = usePadShell();
  const { board, openModules } = usePhoneShell();
  const [query, setQuery] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const counts = useMemo(() => moduleCounts(board, board.allModules), [board]);
  const words = query.trim().toLowerCase();
  const found = board.allModules.filter(({ name }) => name.toLowerCase().includes(words));
  const open = new Set(openModules.map(({ id }) => id));
  const here = found.filter(({ id }) => open.has(id));
  const closed = found.filter(({ id }) => !open.has(id));
  const first = here[0] ?? closed[0];
  return (
    <Sheet label="Modules" className="modules-panel" focusFirst={field}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (words && first) selectModule(first.id);
        }}
      >
        <input
          ref={field}
          type="text"
          aria-label="Find a module"
          placeholder="Find a module"
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          enterKeyHint="go"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      </form>
      {!found.length && (
        <p className="p mut">{words ? "No module with that name." : "Add a module in Ticketry on your Mac."}</p>
      )}
      <ModuleGroup name={`Open on this ${deviceWord()}`} modules={here} counts={counts} canClose />
      <ModuleGroup name="Closed" modules={closed} counts={counts} />
      <ToastPlace at="sheet" />
    </Sheet>
  );
}

function ModuleGroup({
  name,
  modules,
  counts,
  canClose = false,
}: {
  name: string;
  modules: readonly PhoneModule[];
  counts: ReadonlyMap<string, ModuleCounts>;
  canClose?: boolean;
}) {
  const { selectModule, closeModule } = usePadShell();
  if (!modules.length) return null;
  return (
    <section aria-label={name}>
      <h3 className="h">{name}</h3>
      {modules.map((module) => (
        <div className="module-choice" key={module.id}>
          <button type="button" className="row" onClick={() => selectModule(module.id)}>
            <span className="grow">{module.name}</span>
            <WaitingCount count={counts.get(module.id)?.waiting ?? 0} />
          </button>
          {canClose && (
            <button
              type="button"
              className="icon"
              aria-label={`Close ${module.name}`}
              onClick={() => closeModule(module.id)}
            >
              <CloseIcon />
            </button>
          )}
        </div>
      ))}
    </section>
  );
}
