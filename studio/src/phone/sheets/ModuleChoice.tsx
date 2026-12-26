import { useLayoutEffect, useRef } from "react";

import { usePhoneShell } from "../parts/phoneShellContext";

/**
 * The module something new belongs to, as buttons, with the chosen one in view:
 * the Mac's own tabs, those open on this iPad, and the one it goes to now, even
 * when the Mac hides that one. With no tabs at all it is every module. Nothing
 * is chosen when the module it was for is gone.
 */
export function ModuleChoice({
  chosen,
  busy,
  onChoose,
}: {
  chosen: string | null;
  busy: boolean;
  onChoose: (moduleId: string) => void;
}) {
  const { board, openModules } = usePhoneShell();
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    button.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  if (!board.allModules.length) return <p className="warn">Add a module in Ticketry on your Mac first.</p>;
  const tabs = new Set([...board.modules, ...openModules].map(({ id }) => id));
  const offered = board.allModules.filter(({ id }) => !tabs.size || tabs.has(id) || id === chosen);
  return (
    <>
      {!chosen && <p className="warn">Its module is no longer in Ticketry. Choose another one.</p>}
      <div className="modules" role="group" aria-label="Module">
        {offered.map((option) => (
          <button
            key={option.id}
            ref={option.id === chosen ? button : undefined}
            type="button"
            className="opt"
            aria-pressed={option.id === chosen}
            disabled={busy}
            onClick={() => onChoose(option.id)}
          >
            {option.name}
          </button>
        ))}
      </div>
    </>
  );
}
