import { useLayoutEffect, useRef } from "react";

import { waitingCount, type ModuleCounts } from "../parts/boardSelectors";
import { usePhoneShell } from "../parts/phoneShellContext";

function Waiting({ count }: { count: number }) {
  if (!count) return null;
  return (
    <span className="count" aria-label={`${count} waiting for you`}>
      {count}
    </span>
  );
}

export function ModuleTabs({
  current,
  counts,
}: {
  current: string | null;
  counts: ReadonlyMap<string, ModuleCounts>;
}) {
  const { board, openModules, selectModule } = usePhoneShell();
  // One opened from All without a tab here has one for as long as it is shown.
  const shown = current && !openModules.some(({ id }) => id === current) && board.moduleById.get(current);
  const strip = useRef<HTMLElement>(null);

  // Keep the chosen tab in view without moving the strip when it already is.
  useLayoutEffect(() => {
    const tabs = strip.current;
    const tab = tabs?.querySelector<HTMLElement>("[aria-current=true]");
    if (!tabs || !tab) return;
    const left = tab.offsetLeft - tabs.offsetLeft;
    const hidden =
      left < tabs.scrollLeft || left + tab.offsetWidth > tabs.scrollLeft + tabs.clientWidth;
    if (hidden) tabs.scrollLeft = left - 60;
  }, [current]);

  return (
    <nav className="tabs" aria-label="Modules" ref={strip}>
      <button type="button" aria-current={current === null} onClick={() => selectModule(null)}>
        All
        <Waiting count={waitingCount(board)} />
      </button>
      {(shown ? [...openModules, shown] : openModules).map((module) => (
        <button
          key={module.id}
          type="button"
          aria-current={current === module.id}
          onClick={() => selectModule(module.id)}
        >
          {module.name}
          <Waiting count={counts.get(module.id)?.waiting ?? 0} />
        </button>
      ))}
    </nav>
  );
}
