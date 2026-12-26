import { useLayoutEffect, useMemo, useRef, type RefObject } from "react";

import { moduleCounts, waitingCount } from "../../parts/boardSelectors";
import { CloseIcon, FoldIcon, MenuIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { usePadShell } from "./padShellContext";
import { WaitingCount } from "./WaitingCount";

/** The list's button, every module in a menu, the open ones as tabs, and what waits in all of them. */
export function TopBar({
  columnButton,
  columnShown,
  hasColumn,
}: {
  columnButton: RefObject<HTMLButtonElement>;
  columnShown: boolean;
  hasColumn: boolean;
}) {
  const { board, showSheet } = usePhoneShell();
  const { toggleColumn, toggleNow, nowOpen } = usePadShell();
  const waiting = waitingCount(board);
  return (
    <div className="pad-top">
      <button
        ref={columnButton}
        type="button"
        className="bar-button"
        aria-label={columnShown ? "Hide the list" : "Show the list"}
        aria-expanded={columnShown}
        disabled={!hasColumn}
        onClick={toggleColumn}
      >
        <MenuIcon />
      </button>
      <button
        type="button"
        className="bar-button named"
        aria-haspopup="dialog"
        onClick={() => showSheet({ kind: "panel", panel: { part: "shell", name: "modules" } })}
      >
        Modules
        <span className="down"><FoldIcon /></span>
      </button>
      <OpenModuleTabs />
      <button
        type="button"
        className="bar-button named now"
        aria-pressed={nowOpen}
        aria-label={waiting ? `Now, ${waiting} waiting for you` : "Now"}
        onClick={toggleNow}
      >
        Now
        {waiting > 0 && <span className="count" aria-hidden="true">{waiting}</span>}
      </button>
    </div>
  );
}

function OpenModuleTabs() {
  const { board, openModules } = usePhoneShell();
  const { moduleId, nowOpen, selectModule, closeModule } = usePadShell();
  const counts = useMemo(() => moduleCounts(board, board.allModules), [board]);
  const strip = useRef<HTMLElement>(null);
  const current = moduleId && !openModules.some(({ id }) => id === moduleId) && board.moduleById.get(moduleId);
  const tabs = current ? [...openModules, current] : openModules;

  // Keep the chosen tab in view without moving the strip when it already is.
  useLayoutEffect(() => {
    const tab = strip.current?.querySelector<HTMLElement>("[aria-current=true]")?.parentElement;
    const scroller = strip.current;
    if (!tab || !scroller) return;
    const left = tab.offsetLeft - scroller.offsetLeft;
    const right = left + tab.offsetWidth;
    if (left < scroller.scrollLeft || right > scroller.scrollLeft + scroller.clientWidth) {
      scroller.scrollLeft = left - 60;
    }
  }, [moduleId]);

  return (
    <nav className="module-tabs" aria-label="Modules" ref={strip}>
      {tabs.map((module) => {
        const isCurrent = module.id === moduleId;
        return (
          <span key={module.id} className={isCurrent && !nowOpen ? "module-tab chosen" : "module-tab"}>
            <button type="button" aria-current={isCurrent} onClick={() => selectModule(module.id)}>
              {module.name}
              <WaitingCount count={counts.get(module.id)?.waiting ?? 0} />
            </button>
            {isCurrent && (
              <button
                type="button"
                className="close"
                aria-label={`Close ${module.name}`}
                onClick={() => closeModule(module.id)}
              >
                <CloseIcon />
              </button>
            )}
          </span>
        );
      })}
    </nav>
  );
}
