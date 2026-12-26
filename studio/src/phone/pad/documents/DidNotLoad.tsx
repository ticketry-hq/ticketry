import { usePhoneData } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";

/** Why something of the ticket is missing, and a way to try again once the Mac is there. */
export function DidNotLoad({ what, message }: { what: string; message: string }) {
  const { retry } = usePhoneData();
  const { locked } = usePhoneShell();
  return (
    <p className="p">
      {what} did not load. {message}{" "}
      {!locked && <button type="button" className="inline" onClick={retry}>Try again</button>}
    </p>
  );
}
