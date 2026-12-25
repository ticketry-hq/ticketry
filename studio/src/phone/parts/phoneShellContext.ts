import { createContext, useContext } from "react";

import type { PhoneBoard, PhoneRun, PhoneTicket } from "../data/phoneData";
import type { Place } from "../navigation/navigationStack";
import type { UnsentTextStore } from "./unsentText";

export type SheetRequest =
  /** The + button's menu. */
  | { readonly kind: "add" }
  | { readonly kind: "idea" }
  /** A new one, in this module when it is named. */
  | { readonly kind: "conversation"; readonly moduleId?: string }
  | { readonly kind: "rename" | "close"; readonly conversationId: string }
  | { readonly kind: "start" | "move"; readonly ticketId: string }
  | { readonly kind: "more" | "stop"; readonly run: PhoneRun };

export interface ToastAction {
  readonly label: string;
  run(): void;
}

export interface StartInput {
  readonly ticket: PhoneTicket;
  readonly agent: "claude" | "codex";
  /**
   * `build` moves the ticket on and lets its new state choose the agent. `own`
   * uses what is saved for the ticket. `mac` only waits: a move already had
   * Ticketry start one.
   */
  readonly how: "start" | "build" | "own" | "mac";
  /** With `mac`, the ticket's newest run before the move: by now that may be the new one. */
  readonly newestBefore?: string | null;
}

/** What every screen and sheet needs from the shell around it. */
export interface PhoneShell {
  /** The Mac's board, with starts this phone just asked for already showing. */
  readonly board: PhoneBoard;
  /** Read only: the Mac is not answering. */
  readonly locked: boolean;
  readonly unsent: UnsentTextStore;
  open(place: Place, options?: { replace?: boolean }): void;
  back(): void;
  /** Goes back because this screen has nothing left to show, unless the person already left it. */
  leave(place: Place): void;
  selectModule(moduleId: string | null): void;
  goHome(moduleId: string | null): void;
  showSheet(sheet: SheetRequest): void;
  /** Closes the sheet because its work is done. */
  closeSheet(): void;
  /** Closes it because the person walked away; says so when a draft stays behind. */
  dismissSheet(): void;
  say(text: string, action?: ToastAction): void;
  /** Stays until it is read: a failure the person never saw is a lost one. */
  sayProblem(text: string, retry?: () => void): void;
  start(input: StartInput): void;
  startGroup(ticket: PhoneTicket, count: number): void;
}

const PhoneShellContext = createContext<PhoneShell | null>(null);

export const PhoneShellProvider = PhoneShellContext.Provider;

export function usePhoneShell(): PhoneShell {
  const shell = useContext(PhoneShellContext);
  if (!shell) throw new Error("PhoneShellProvider is missing.");
  return shell;
}
