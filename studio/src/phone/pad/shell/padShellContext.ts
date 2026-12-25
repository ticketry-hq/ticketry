import { createContext, useContext } from "react";

import type { ChangesPlace, Place } from "../../navigation/navigationStack";
import type { PadRecord, PadRecordStore } from "../../navigation/padRecord";

/** What the left column and the work area need from the layout around them, beside the phone shell. */
export interface PadShell {
  /** The module whose list the left column shows. Null while none is open. */
  readonly moduleId: string | null;
  readonly place: Place;
  readonly nowOpen: boolean;
  readonly record: PadRecord;
  readonly recordStore: PadRecordStore;
  /** Opens a module, giving it a tab, where the person left it. */
  selectModule(moduleId: string): void;
  closeModule(moduleId: string): void;
  /** Opens a module on one thing of it. */
  openInModule(moduleId: string, place: Place): void;
  /** Another tab of what is open. */
  showTab(place: Place): void;
  /** Shows a row of the left column in the work area. */
  pick(place: Place): void;
  /**
   * Where a ticket opens: on the chat of an agent that waits for the person,
   * else on the tab last used there, else on its details.
   */
  ticketPlace(ticketId: string): Place;
  /** From inside the work area: one step further, with a way back. */
  openTicket(ticketId: string): void;
  openChanges(changes: Omit<ChangesPlace, "screen">): void;
  toggleNow(): void;
  /** Shows or hides the left column. */
  toggleColumn(): void;
  /** Shows the left column with its search ready to type in. */
  searchModule(): void;
}

const PadShellContext = createContext<PadShell | null>(null);

export const PadShellProvider = PadShellContext.Provider;

export function usePadShell(): PadShell {
  const shell = useContext(PadShellContext);
  if (!shell) throw new Error("PadShellProvider is missing.");
  return shell;
}
