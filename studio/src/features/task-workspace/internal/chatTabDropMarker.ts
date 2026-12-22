import type { DropIntent } from "../../../shared/dragDrop/axisPlacement";

/**
 * Where the drop marker for a terminal tab is drawn when its run's development
 * chat tab follows it. That chat tab is not in the saved order, so a tab dropped on the
 * terminal's far side is saved right after the terminal and then drawn after
 * the chat tab. The marker goes where the tab will land: the far marker moves
 * from the terminal's far edge to the chat tab's far edge.
 */
export function terminalTabDropMarker(
  intent: DropIntent | null,
  hasChatTab: boolean,
): DropIntent | null {
  return hasChatTab && intent === "far" ? null : intent;
}

/** A development chat tab shows only its terminal's far marker; it is never a target itself. */
export function chatTabDropMarker(terminalIntent: DropIntent | null): DropIntent | null {
  return terminalIntent === "far" ? "far" : null;
}
