import type { PhoneBoard } from "../data/phoneData";
import type { SheetRequest } from "../parts/phoneShellContext";
import { conversationSubject, subjectOf, ticketSubject, type RunSubject } from "../parts/runSubject";
import { CloseSheet } from "./CloseSheet";
import { ConversationSheet } from "./ConversationSheet";
import { IdeaSheet } from "./IdeaSheet";
import { MoreSheet } from "./MoreSheet";
import { MoveSheet } from "./MoveSheet";
import { RenameSheet } from "./RenameSheet";
import { StartSheet } from "./StartSheet";
import { StopSheet } from "./StopSheet";

const ABOUT_NOTHING = ["add", "idea", "conversation", "panel"] as const;
type AboutSomething = Exclude<SheetRequest, { kind: (typeof ABOUT_NOTHING)[number] }>;

const isAboutSomething = (sheet: SheetRequest): sheet is AboutSomething =>
  !(ABOUT_NOTHING as readonly string[]).includes(sheet.kind);

function sheetSubject(board: PhoneBoard, sheet: AboutSomething): RunSubject | null {
  if ("run" in sheet) return subjectOf(board, sheet.run);
  if ("ticketId" in sheet) {
    const ticket = board.ticketById.get(sheet.ticketId);
    return ticket ? ticketSubject(ticket) : null;
  }
  const conversation = board.conversationById.get(sheet.conversationId);
  return conversation ? conversationSubject(conversation) : null;
}

/** False once what the sheet is about left the board: the shell then drops the sheet. */
export function sheetApplies(board: PhoneBoard, sheet: SheetRequest): boolean {
  return !isAboutSomething(sheet) || sheetSubject(board, sheet) !== null;
}

/** Draws the one open sheet. The + menu belongs to its button, and a panel to the wide layouts. */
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
  if (sheet.kind === "conversation") return <ConversationSheet moduleInView={moduleInView} />;
  const subject = isAboutSomething(sheet) ? sheetSubject(board, sheet) : null;
  if (!subject) return null;
  if ("run" in sheet) {
    return sheet.kind === "more"
      ? <MoreSheet subject={subject} run={sheet.run} />
      : <StopSheet subject={subject} run={sheet.run} />;
  }
  if (subject.kind === "ticket") {
    return sheet.kind === "start"
      ? <StartSheet ticket={subject.ticket} />
      : <MoveSheet ticket={subject.ticket} />;
  }
  return sheet.kind === "rename"
    ? <RenameSheet conversation={subject.conversation} />
    : <CloseSheet conversation={subject.conversation} />;
}
