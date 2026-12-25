import { isIpad } from "../parts/device";
import type { BoardView, Connection, PhoneBoard } from "./phoneData";

/** What the board area says: a board once there is one, else why there is none. */
export function boardView(
  board: PhoneBoard | null,
  connection: Connection,
  loadFailure: string | null,
): BoardView {
  if (board) return { status: "ready", board };
  if (loadFailure) return { status: "failed", message: loadFailure };
  switch (connection.state) {
    case "offline": return {
      status: "failed",
      message: "Your Mac is not answering. Check that it is awake and Ticketry is open.",
    };
    case "removed": return {
      status: "failed",
      message: `Your Mac no longer accepts this ${isIpad() ? "iPad" : "phone"}. Connect it again.`,
    };
    case "needs_update": return {
      status: "failed",
      message: "This app and Ticketry on your Mac are different versions. Update both.",
    };
    default: return { status: "loading" };
  }
}
