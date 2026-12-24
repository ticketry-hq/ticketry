import type { PhoneBoard, PhoneTicket } from "../data/phoneData";
import type { SheetRequest } from "../parts/phoneShellContext";
import { IdeaSheet } from "./IdeaSheet";
import { MoreSheet } from "./MoreSheet";
import { MoveSheet } from "./MoveSheet";
import { StartSheet } from "./StartSheet";
import { StopSheet } from "./StopSheet";

function ticketOf(board: PhoneBoard, sheet: SheetRequest): PhoneTicket | null {
  if ("ticketId" in sheet) return board.ticketById.get(sheet.ticketId) ?? null;
  if ("run" in sheet) return board.ticketById.get(sheet.run.ticketId) ?? null;
  return null;
}

/** False once the sheet's ticket left the board: the shell then drops the sheet. */
export function sheetApplies(board: PhoneBoard, sheet: SheetRequest): boolean {
  return sheet.kind === "add" || sheet.kind === "idea" || ticketOf(board, sheet) !== null;
}

/** Draws the one open sheet. The + menu belongs to its button and is drawn there. */
export function SheetHost({
  board,
  sheet,
  moduleInView,
}: {
  board: PhoneBoard;
  sheet: SheetRequest;
  moduleInView: string | null;
}) {
  if (sheet.kind === "idea") return <IdeaSheet moduleInView={moduleInView} />;
  const ticket = ticketOf(board, sheet);
  if (!ticket) return null;
  switch (sheet.kind) {
    case "start":
      return <StartSheet ticket={ticket} />;
    case "move":
      return <MoveSheet ticket={ticket} />;
    case "more":
      return <MoreSheet ticket={ticket} run={sheet.run} />;
    case "stop":
      return <StopSheet ticket={ticket} run={sheet.run} />;
    default:
      return null;
  }
}
