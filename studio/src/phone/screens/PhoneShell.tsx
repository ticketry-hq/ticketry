import { usePhoneData } from "../data/phoneData";
import { forgetPadRecord } from "../navigation/padRecord";
import { ScreenMemoryProvider } from "../navigation/screenMemory";
import { ToastProvider } from "../parts/toast";
import { forgetUnsentText } from "../parts/unsentText";
import { BoardShell } from "./BoardShell";
import { BoardFailed, BoardLoading, NeedsUpdate } from "./BoardGate";

/** A paired phone: the board when there is one, or why there is not. */
export function PhoneShell({
  justPaired = false,
  onDisconnected,
}: {
  justPaired?: boolean;
  onDisconnected: () => void;
}) {
  const { board, connection, macId, macName, disconnect } = usePhoneData();
  const onDisconnect = async () => {
    await disconnect();
    forgetUnsentText();
    forgetPadRecord(macId);
    onDisconnected();
  };
  if (connection.state === "needs_update") return <NeedsUpdate onDisconnect={onDisconnect} />;
  if (board.status === "ready") {
    return (
      <ScreenMemoryProvider>
        <ToastProvider>
          <BoardShell board={board.board} greeting={justPaired ? `${macName} connected` : null} />
        </ToastProvider>
      </ScreenMemoryProvider>
    );
  }
  if (board.status === "loading" && connection.state !== "offline") return <BoardLoading />;
  return (
    <BoardFailed
      message={
        board.status === "failed"
          ? board.message
          : `${macName} did not answer. Check that it is awake and that Ticketry is open.`
      }
      onDisconnect={onDisconnect}
    />
  );
}
