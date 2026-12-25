import { useLayoutEffect, useRef } from "react";

import { usePhoneShell } from "../parts/phoneShellContext";

/** The module something new belongs to, as buttons, with the chosen one in view. */
export function ModuleChoice({
  chosen,
  busy,
  onChoose,
}: {
  chosen: string | null;
  busy: boolean;
  onChoose: (moduleId: string) => void;
}) {
  const { board } = usePhoneShell();
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    button.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  if (!chosen) return <p className="warn">Add a module in Ticketry on your Mac first.</p>;
  return (
    <div className="modules" role="group" aria-label="Module">
      {board.modules.map((option) => (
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
  );
}
