import type { PhoneModule } from "../../data/phoneData";
import { usePadShell } from "../shell/padShellContext";

/** The foot of the left column: the changes in the module's own checkout. */
export function ModuleChangesRow({ module }: { module: PhoneModule }) {
  const { place, pick } = usePadShell();
  if (!module.folderLinked) return null;
  const chosen = place.screen === "changes" && place.moduleId === module.id && place.ticketId === null;
  return (
    <button
      type="button"
      className={chosen ? "column-row chosen" : "column-row"}
      aria-current={chosen || undefined}
      onClick={() => pick({ screen: "changes", moduleId: module.id, ticketId: null })}
    >
      <span className="grow">
        <b>Changes</b>
        <small>In the module's folder and the worktrees</small>
      </span>
    </button>
  );
}
