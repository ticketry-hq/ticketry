import { deviceWord } from "../../parts/device";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { DidNotLoad } from "./DidNotLoad";

/** A file that is not here: nothing of them is kept, so without the Mac there is nothing to show. */
export function NotRead({ what, message }: { what: string; message: string }) {
  const { locked } = usePhoneShell();
  return locked
    ? <p className="p">{what} is not kept on this {deviceWord()}. It needs your Mac, which is not connected now.</p>
    : <DidNotLoad what={what} message={message} />;
}
