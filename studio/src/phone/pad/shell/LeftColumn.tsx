import type { RefObject } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { ModuleColumn } from "./ModuleColumn";
import { NowColumn } from "./NowColumn";
import { usePadShell } from "./padShellContext";

/** One module's list, or what waits in every module while Now is open. */
export function LeftColumn({
  isDrawer,
  search,
  searching,
  onSearching,
}: {
  /** Over the work area instead of beside it. */
  isDrawer: boolean;
  search: RefObject<HTMLInputElement>;
  searching: boolean;
  onSearching: (searching: boolean) => void;
}) {
  const { board } = usePhoneShell();
  const { moduleId, nowOpen } = usePadShell();
  const module = moduleId ? board.moduleById.get(moduleId) : undefined;
  return (
    <aside
      className={isDrawer ? "pad-column drawer" : "pad-column"}
      aria-label={nowOpen ? "Now" : module?.name}
    >
      {nowOpen ? (
        <NowColumn />
      ) : (
        module && (
          <ModuleColumn
            key={module.id}
            module={module}
            search={search}
            searching={searching}
            onSearching={onSearching}
          />
        )
      )}
    </aside>
  );
}
